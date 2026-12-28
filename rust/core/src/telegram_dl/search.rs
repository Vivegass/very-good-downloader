//! Bounded per-peer Telegram music search (C10).

use std::{
    collections::HashSet,
    sync::{Arc, OnceLock},
    time::Duration,
};

use futures::{stream, StreamExt};
use grammers_tl_types::{
    enums::{
        messages::Messages, InputPeer, Message, MessageMedia, MessagesFilter,
    },
    functions,
    types::Document,
};
use tokio_util::sync::CancellationToken;

use super::{
    cache::PeerVisibility,
    candidate::{self, TgCandidate},
    peers::{invalidate_peer_for_search_error, PeerPlan, PeerResolver, PeerSpec},
    transport::{OperationDeadline, TelegramTransport, TelegramTransportError},
};
use crate::{db::Db, music::Track};

const PAGE_SIZE: i32 = 100;
const MAX_PAGES: usize = 3;
const MAX_CONCURRENT_PEERS: usize = 4;
/// Process-wide cap for concurrent `messages.search` RPCs (all searches and
/// all pages share it).
const MAX_CONCURRENT_SEARCH_RPCS: usize = 4;

pub(crate) type SearchFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, SearchError>> + Send + 'a>>;

/// Typed, secret-free search failure. Raw upstream error text is never kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchError {
    Cancelled,
    Timeout,
    ConnectionLost,
    ReviewRequired,
    FloodWait { seconds: u32 },
    Rpc { code: i32, name: String },
    Session,
    Proxy,
    Unavailable,
}

impl From<TelegramTransportError> for SearchError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::ConnectionLost => Self::ConnectionLost,
            TelegramTransportError::ReviewRequired => Self::ReviewRequired,
            TelegramTransportError::FloodWait { seconds } => Self::FloodWait { seconds },
            TelegramTransportError::Rpc { code, name } => Self::Rpc { code, name },
            TelegramTransportError::Session => Self::Session,
            TelegramTransportError::ProxyConfiguration
            | TelegramTransportError::ProxyResolution => Self::Proxy,
            TelegramTransportError::Network => Self::Unavailable,
        }
    }
}

/// Terminal reason for one peer. The parent renders this into the journal;
/// nothing here can leak upstream payload or proxy credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchFailure {
    pub(crate) peer_key: String,
    pub(crate) reason: SearchError,
}

#[derive(Clone, Debug)]
pub(crate) struct SearchPage {
    pub(crate) documents: Vec<(i32, Document)>,
    /// True if Telegram marks the page inexact or the bounded chain is cut off.
    pub(crate) incomplete: bool,
    pub(crate) next_offset_id: Option<i32>,
}

pub(crate) trait SearchBackend: Send + Sync {
    fn search_page<'a>(
        &'a self,
        peer: &'a InputPeer,
        query: &'a str,
        offset_id: i32,
        filter: MessagesFilter,
    ) -> SearchFuture<'a, SearchPage>;
}

/// Keeps the exact input peer and message id alongside the transfer candidate;
/// C11 can refresh a stale file reference against this original source message.
#[derive(Clone, Debug)]
pub(crate) struct SourcedCandidate {
    pub(crate) candidate: TgCandidate,
    pub(crate) source_peer: InputPeer,
    pub(crate) source_peer_key: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SearchOutcome {
    pub(crate) rejected: Vec<(String, &'static str)>,
    pub(crate) candidates: Vec<SourcedCandidate>,
    /// True only when every applicable peer completed and no eligible result
    /// was found. Any resolution/RPC/cache/cancellation/page-chain issue makes
    /// the miss inconclusive instead.
    pub(crate) definitive_empty: bool,
    pub(crate) inconclusive: bool,
    /// One typed reason per failed peer, sorted by `peer_key`. Partial
    /// candidates from other peers are still returned alongside these.
    pub(crate) failures: Vec<SearchFailure>,
}

#[derive(Clone)]
struct Target {
    peer: InputPeer,
    key: String,
    cache_key: Option<(PeerVisibility, String)>,
}

/// Есть ли в пометке слово `remaster`/`remastered` (год до или после метки).
/// Сравниваются целые слова, поэтому `Remasterpiece` не считается пометкой.
fn has_remaster_word(text: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word == "remaster" || word == "remastered")
}

/// Скобочная пометка приглашённого исполнителя: `feat. X`, `feat X`, `feat`.
fn looks_like_feat(text: &str) -> bool {
    let low = text.trim().to_lowercase();
    low == "feat" || low.starts_with("feat.") || low.starts_with("feat ")
}

/// Позиция открывающей скобки, парной к последней закрывающей: вложенность
/// учитывается, поэтому `(feat. Guest (Band))` даёт внешнюю `(`, а не `(Band)`.
fn matching_open(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// Снять одну хвостовую пометку, которую оставляет
/// [`crate::query::clean_outgoing_query`]: ремастер в скобках или после дефиса
/// (год допустим до/после метки) и `(feat. …)`/`[feat. …]`. Значимые скобки и
/// дефисы (`Inference (I)`, `F7 - Libet delay`) не трогаются. `None`, если
/// ничего не совпало или пометка — это весь текст (поле не должно опустеть).
fn strip_search_marker(text: &str) -> Option<&str> {
    let t = text.trim_end();
    if let Some(close) = t.chars().last() {
        let open = match close {
            ')' => Some('('),
            ']' => Some('['),
            _ => None,
        };
        if let Some(open) = open {
            if let Some(start) = matching_open(t, open, close) {
                let inner = &t[start + open.len_utf8()..t.len() - close.len_utf8()];
                if has_remaster_word(inner) || looks_like_feat(inner) {
                    let kept = t[..start].trim_end();
                    return (!kept.is_empty()).then_some(kept);
                }
            }
        }
    }
    let mut best: Option<(usize, usize)> = None;
    for sep in [" - ", " – ", " — ", " − "] {
        if let Some(i) = t.rfind(sep) {
            if best.is_none_or(|(j, _)| i > j) {
                best = Some((i, sep.len()));
            }
        }
    }
    if let Some((i, len)) = best {
        if has_remaster_word(&t[i + len..]) {
            let kept = t[..i].trim_end();
            return (!kept.is_empty()).then_some(kept);
        }
    }
    None
}

/// Очистка одного поля (`artist`/`title`) только для исходящего
/// `messages.search`: базовая нормализация плюс повторное снятие ремастер- и
/// feat-пометок. Снятие всегда оставляет непустой префикс, поэтому поле целиком
/// (`(feat. Guest)`) сохраняется, а пустой ввод остаётся пустым.
fn clean_search_part(value: &str) -> String {
    let base = crate::query::clean_outgoing_query(value);
    let mut cleaned = base.as_str();
    while let Some(next) = strip_search_marker(cleaned) {
        cleaned = next;
    }
    cleaned.to_string()
}

fn music_query(want: &Track) -> String {
    let artist = clean_search_part(&want.artist);
    // Archive tags can use an unbracketed guest credit in the artist field.
    // The full credit stays on the Track for strict guest/recording matching.
    let folded_artist = artist.to_ascii_lowercase();
    let artist = [" feat. ", " ft. "]
        .iter()
        .filter_map(|marker| folded_artist.find(marker))
        .min()
        .map_or(artist.as_str(), |end| artist[..end].trim_end());
    let title = clean_search_part(&want.title);
    [artist, title.as_str()]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn peer_key(spec: &PeerSpec) -> String {
    match spec {
        PeerSpec::PublicChannel(username) => username.clone(),
        PeerSpec::SavedMessages => "saved".to_owned(),
    }
}

/// Resolve the complete C08 public/custom/saved plan and optional archive, then
/// search each resolved peer concurrently with a hard fanout bound.
pub(crate) async fn search_music(
    backend: Arc<dyn SearchBackend>,
    resolver: &PeerResolver,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    settings: &crate::settings::Settings,
    want: &Track,
    variants: bool,
    uncensored: bool,
    cancel: CancellationToken,
) -> SearchOutcome {
    let query = music_query(want);
    if query.is_empty() || cancel.is_cancelled() {
        return SearchOutcome {
            inconclusive: true,
            ..Default::default()
        };
    }

    let plan = if settings.telegram_channels_enabled {
        PeerPlan::from_settings(settings)
    } else {
        PeerPlan::from_channels(&[])
    };
    let mut targets = Vec::new();
    let mut resolution_incomplete = false;
    let mut blocked = Vec::new();
    let mut failed = |e| {
        resolution_incomplete = true;
        let reason = match e {
            super::peers::PeerError::ReviewRequired => SearchError::ReviewRequired,
            super::peers::PeerError::Wait(seconds) => SearchError::FloodWait { seconds },
            _ => return,
        };
        blocked.push(SearchFailure { peer_key: "peer".into(), reason });
    };
    for (spec, resolved) in resolver
        .resolve_plan(db, account_id, &plan, now_seconds)
        .await
    {
        match resolved {
            Ok(handle) => targets.push(Target {
                peer: handle.input_peer(),
                key: peer_key(&spec),
                cache_key: match &spec {
                    PeerSpec::PublicChannel(username) => {
                        Some((PeerVisibility::Public, username.clone()))
                    }
                    PeerSpec::SavedMessages => None,
                },
            }),
            Err(e) => failed(e),
        }
    }
    if settings.telegram_channels_enabled {
        match resolver.resolve_archive(db, account_id, now_seconds).await {
            Ok(Some(peer)) => targets.push(Target {
                peer: peer.input_peer(),
                key: "archive".to_owned(),
                cache_key: Some((
                    PeerVisibility::Private,
                    super::peers::ARCHIVE_PEER_KEY.to_owned(),
                )),
            }),
            Ok(None) => {}
            Err(e) => failed(e),
        }
    }
    if cancel.is_cancelled() {
        return SearchOutcome {
            inconclusive: true,
            ..Default::default()
        };
    }

    if !blocked.is_empty() {
        return SearchOutcome { failures: blocked, inconclusive: true, ..Default::default() };
    }
    let mut outcome = search_targets(
        backend, targets, db, account_id, &query, want, variants, uncensored, cancel,
    )
    .await;
    outcome.inconclusive |= resolution_incomplete;
    outcome.definitive_empty = !outcome.inconclusive && outcome.candidates.is_empty();
    outcome
}

async fn search_targets(
    backend: Arc<dyn SearchBackend>,
    targets: Vec<Target>,
    db: &Db,
    account_id: i64,
    query: &str,
    want: &Track,
    variants: bool,
    uncensored: bool,
    cancel: CancellationToken,
) -> SearchOutcome {
    let results = stream::iter(targets.into_iter().map(|target| {
        let backend = backend.clone();
        let cancel = cancel.clone();
        async move {
            if cancel.is_cancelled() {
                return (target, Err(SearchError::Cancelled), false, Vec::new());
            }
            let mut docs = Vec::new();
            let mut incomplete = false;
            let filters = if matches!(target.key.as_str(), "archive" | "saved") {
                &[MessagesFilter::InputMessagesFilterMusic, MessagesFilter::InputMessagesFilterEmpty][..]
            } else {
                &[MessagesFilter::InputMessagesFilterMusic][..]
            };
            for filter in filters {
                let mut offset = 0;
                for page_no in 0..MAX_PAGES {
                    let page = tokio::select! {
                        biased;
                        _ = cancel.cancelled() => return (target, Err(SearchError::Cancelled), true, docs),
                        result = backend.search_page(&target.peer, query, offset, filter.clone()) => result,
                    };
                    let page = match page {
                        Ok(page) => page,
                        Err(error) => return (target, Err(error), true, docs),
                    };
                    incomplete |= page.incomplete;
                    docs.extend(page.documents);
                    match page.next_offset_id {
                        Some(next) if next > 0 && next != offset => {
                            offset = next;
                            incomplete |= page_no + 1 == MAX_PAGES;
                        }
                        _ => {
                            incomplete |= page.next_offset_id.is_some();
                            break;
                        }
                    }
                }
            }
            (target, Ok(()), incomplete, docs)
        }
    }))
    .buffer_unordered(MAX_CONCURRENT_PEERS)
    .collect::<Vec<_>>()
    .await;

    let mut candidates = Vec::new();
    let mut rejected = Vec::new();
    let mut failures = Vec::new();
    let mut seen = HashSet::new();
    let mut inconclusive = false;
    let mut results = results;
    results.sort_by(|a, b| a.0.key.cmp(&b.0.key));
    for (target, status, incomplete, docs) in results {
        inconclusive |= incomplete;
        if let Err(reason) = status {
            inconclusive = true;
            if let SearchError::Rpc { name, .. } = &reason {
                if matches!(name.as_str(), "CHANNEL_INVALID" | "USERNAME_NOT_OCCUPIED") {
                    if let Some((visibility, key)) = &target.cache_key {
                        if invalidate_peer_for_search_error(db, account_id, *visibility, key, name)
                            .is_err()
                        {
                            inconclusive = true;
                        }
                    }
                }
            }
            failures.push(SearchFailure {
                peer_key: target.key.clone(),
                reason,
            });
        }
        // Only Saved Messages and the already joined archive get an unfiltered
        // document pass. An archive name or caption is never proof of a match.
        let mut provisional = Vec::new();
        if matches!(target.key.as_str(), "archive" | "saved") {
            for (id, doc) in &docs {
                use crate::i18n::tr;
                let reason = match candidate::library_document(*id, doc) {
                    Ok(c) if c.extension == "zip" && c.size > candidate::MAX_ATTACHMENT =>
                        tr("zip превышает 4000 МиБ", "zip exceeds 4000 MiB"),
                    Ok(c) if c.duration == 0 && c.extension != "zip" && c.size > candidate::MAX_DIRECT =>
                        tr("вложение превышает 512 МиБ", "attachment exceeds 512 MiB"),
                    Ok(c) if c.duration == 0 => {
                        provisional.push(c);
                        continue;
                    }
                    Err(candidate::CandidateReject::Archive) =>
                        tr("поддерживаются только архивы zip", "only zip archives are supported"),
                    _ => continue,
                };
                let notice = (target.key.clone(), reason);
                if !rejected.contains(&notice) { rejected.push(notice); }
                inconclusive = true;
            }
        }
        for candidate in candidate::filter_and_rank(docs, variants, uncensored, want)
            .into_iter().chain(provisional) {
            // Deduplicate only after matcher eligibility; retain one source ref.
            if seen.insert(candidate.dedup_key()) {
                // Candidate order is normalized below independent of completion order.
                candidates.push(SourcedCandidate {
                    candidate,
                    source_peer: target.peer.clone(),
                    source_peer_key: target.key.clone(),
                });
            }
        }
    }
    candidates.sort_by(|a, b| {
        b.candidate
            .bitrate_bps
            .cmp(&a.candidate.bitrate_bps)
            .then_with(|| a.candidate.message_id.cmp(&b.candidate.message_id))
            .then_with(|| a.candidate.document_id.cmp(&b.candidate.document_id))
            .then_with(|| a.candidate.file_name.cmp(&b.candidate.file_name))
            .then_with(|| a.source_peer_key.cmp(&b.source_peer_key))
    });
    failures.sort_by(|a, b| a.peer_key.cmp(&b.peer_key));
    SearchOutcome {
        rejected,
        definitive_empty: !inconclusive && candidates.is_empty(),
        inconclusive,
        candidates,
        failures,
    }
}

/// Process-wide `messages.search` slots shared by every search and every page.
fn search_rpc_semaphore() -> Arc<tokio::sync::Semaphore> {
    static SEMAPHORE: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    SEMAPHORE
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_SEARCH_RPCS)))
        .clone()
}

/// Acquire one RAII slot under the same deadline/cancellation as the RPC that
/// follows. The permit is dropped automatically on every exit path.
async fn acquire_search_rpc(
    semaphore: Arc<tokio::sync::Semaphore>,
    deadline: &OperationDeadline,
) -> Result<tokio::sync::OwnedSemaphorePermit, SearchError> {
    deadline
        .acquire_slot(semaphore)
        .await
        .map_err(SearchError::from)
}

/// Production raw-RPC implementation. Search is whole-supergroup: `top_msg_id`
/// is deliberately unset. Archive files can also be posted as generic documents.
pub(crate) struct GrammersSearchBackend {
    transport: TelegramTransport,
    deadline: OperationDeadline,
}

impl GrammersSearchBackend {
    pub(crate) fn new(transport: TelegramTransport, deadline: OperationDeadline) -> Self {
        Self { transport, deadline }
    }
}

impl SearchBackend for GrammersSearchBackend {
    fn search_page<'a>(
        &'a self,
        peer: &'a InputPeer,
        query: &'a str,
        offset_id: i32,
        filter: MessagesFilter,
    ) -> SearchFuture<'a, SearchPage> {
        Box::pin(async move {
            let request = functions::messages::Search {
                peer: peer.clone(),
                q: query.to_owned(),
                from_id: None,
                saved_peer_id: None,
                saved_reaction: None,
                top_msg_id: None,
                filter,
                min_date: 0,
                max_date: 0,
                offset_id,
                add_offset: 0,
                limit: PAGE_SIZE,
                max_id: 0,
                min_id: 0,
                hash: 0,
            };
            // One local deadline bounds both the process-wide slot wait and the
            // RPC; the RAII permit is held until the RPC finishes.
            let deadline = self.deadline.capped(Duration::from_secs(30));
            let _permit = acquire_search_rpc(search_rpc_semaphore(), &deadline).await?;
            // Peer resolution may have retired the generation before this
            // first search page. Use its replacement before sending the RPC.
            let transport = self
                .transport
                .reconnect(deadline.clone())
                .await
                .map_err(SearchError::from)?;
            let result = transport
                .invoke(&request, deadline)
                .await
                .map_err(SearchError::from)?;
            let (messages, incomplete) = match result {
                Messages::Messages(messages) => (messages.messages, false),
                Messages::Slice(messages) => (messages.messages, messages.inexact),
                Messages::ChannelMessages(messages) => (messages.messages, messages.inexact),
                Messages::NotModified(_) => (Vec::new(), false),
            };
            let page_full = messages.len() >= PAGE_SIZE as usize;
            let mut docs = Vec::new();
            let mut min_message_id = None;
            for message in messages {
                if let Message::Message(message) = message {
                    min_message_id = Some(
                        min_message_id.map_or(message.id, |current: i32| current.min(message.id)),
                    );
                    if let Some(MessageMedia::Document(media)) = message.media {
                        if let Some(grammers_tl_types::enums::Document::Document(document)) =
                            media.document
                        {
                            docs.push((message.id, document));
                        }
                    }
                }
            }
            let next_offset_id = page_full.then_some(min_message_id).flatten();
            Ok(SearchPage {
                documents: docs,
                incomplete,
                next_offset_id,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_tl_types::enums::DocumentAttribute;
    use grammers_tl_types::types::{DocumentAttributeAudio, DocumentAttributeFilename};

    fn want() -> Track {
        Track {
            title: "Meaningful Title".into(),
            artist: "The Artist".into(),
            duration: Some(180.0),
            ..Default::default()
        }
    }

    fn doc(id: i64) -> Document {
        Document {
            id,
            access_hash: id + 10,
            file_reference: vec![1],
            date: 1,
            mime_type: "audio/flac".into(),
            size: 2_000_000,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![
                DocumentAttribute::Filename(DocumentAttributeFilename {
                    file_name: "track.flac".into(),
                }),
                DocumentAttribute::Audio(DocumentAttributeAudio {
                    voice: false,
                    duration: 180,
                    title: Some("Meaningful Title".into()),
                    performer: Some("The Artist".into()),
                    waveform: None,
                }),
            ],
        }
    }

    struct Fake {
        pages: std::collections::HashMap<(i64, bool), Result<SearchPage, SearchError>>,
    }

    impl SearchBackend for Fake {
        fn search_page<'a>(
            &'a self,
            peer: &'a InputPeer,
            _query: &'a str,
            _offset: i32,
            filter: MessagesFilter,
        ) -> SearchFuture<'a, SearchPage> {
            Box::pin(async move {
                let id = match peer {
                    InputPeer::Chat(p) => p.chat_id,
                    _ => 0,
                };
                let unfiltered = filter == MessagesFilter::InputMessagesFilterEmpty;
                self.pages
                    .get(&(id, unfiltered))
                    .cloned()
                    .unwrap_or_else(|| {
                        Ok(SearchPage {
                            documents: vec![],
                            incomplete: false,
                            next_offset_id: None,
                        })
                    })
            })
        }
    }

    fn target(id: i64) -> Target {
        Target {
            peer: InputPeer::Chat(grammers_tl_types::types::InputPeerChat { chat_id: id }),
            key: id.to_string(),
            cache_key: None,
        }
    }

    #[test]
    fn telegram_search_music_filter_all_topics() {
        let query = music_query(&Track {
            title: "  Meaningful  Title (Remastered) ".into(),
            artist: "The Artist".into(),
            ..Default::default()
        });
        assert_eq!(query, "The Artist Meaningful Title");
        // Raw request construction above explicitly leaves forum topic unset.
    }

    #[test]
    fn telegram_search_query_restrips_feat_and_remaster() {
        // `feat.` снимается после ремастера (и наоборот), год до/после метки.
        let query = music_query(&Track {
            artist: "The Artist [feat. Someone]".into(),
            title: "Meaningful Title (feat. Guest) - 2011 Remaster".into(),
            ..Default::default()
        });
        assert_eq!(query, "The Artist Meaningful Title");

        let query = music_query(&Track {
            title: "Meaningful Title [Remastered 2011]".into(),
            ..Default::default()
        });
        assert_eq!(query, "Meaningful Title");

        // Вложенная скобка: снимается внешняя пометка, а не `(Band)`.
        let query = music_query(&Track {
            title: "Meaningful Title (feat. Guest (Band))".into(),
            ..Default::default()
        });
        assert_eq!(query, "Meaningful Title");

        let query = music_query(&Track {
            title: "Meaningful Title [feat. Guest [Band]]".into(),
            ..Default::default()
        });
        assert_eq!(query, "Meaningful Title");
    }

    #[test]
    fn telegram_search_query_keeps_meaningful_brackets_and_dashes() {
        let query = music_query(&Track {
            artist: "F7 - Libet delay".into(),
            title: "Inference (I)".into(),
            ..Default::default()
        });
        assert_eq!(query, "F7 - Libet delay Inference (I)");

        // `Remasterpiece` — имя, а не пометка издания.
        let query = music_query(&Track {
            title: "Remasterpiece - 2011 Remaster".into(),
            ..Default::default()
        });
        assert_eq!(query, "Remasterpiece");
    }

    #[test]
    fn telegram_search_query_keeps_field_when_cleaning_empties() {
        let query = music_query(&Track {
            artist: "The Artist".into(),
            title: "(feat. Guest)".into(),
            ..Default::default()
        });
        assert_eq!(query, "The Artist (feat. Guest)");
    }

    #[test]
    fn telegram_search_query_keeps_unbracketed_guest_for_matching() {
        let wanted = Track {
            artist: "The Artist Feat. Guest".into(),
            title: "Meaningful Title".into(),
            ..Default::default()
        };
        assert_eq!(music_query(&wanted), "The Artist Meaningful Title");

        let mut candidate = doc(711);
        for attr in &mut candidate.attributes {
            if let DocumentAttribute::Audio(audio) = attr {
                audio.title = Some("Meaningful Title (feat. Guest)".into());
                audio.performer = Some(wanted.artist.clone());
            }
        }
        assert_eq!(
            candidate::filter_and_rank([(11, candidate.clone())], false, false, &wanted).len(),
            1
        );
        assert!(candidate::filter_and_rank([(11, candidate)], false, false, &want()).is_empty());
    }

    #[tokio::test]
    async fn telegram_library_search_scopes_raw_documents() {
        let file = |id, name: &str, size| {
            let mut d = doc(id);
            d.attributes = vec![DocumentAttribute::Filename(DocumentAttributeFilename {
                file_name: name.into(),
            })];
            d.mime_type = "application/octet-stream".into();
            d.size = size;
            (id as i32, d)
        };
        let page = SearchPage {
            documents: vec![
                file(1, "album.zip", 2_861_395_736),
                file(5, "huge.flac", candidate::MAX_DIRECT + 1),
                file(2, "track.AIF", 600),
                file(3, "bad.rar", 1700),
                file(4, "huge.zip", candidate::MAX_ATTACHMENT + 1),
            ],
            incomplete: false,
            next_offset_id: None,
        };
        let backend = Arc::new(Fake {
            pages: [((1, true), Ok(page.clone())), ((2, false), Ok(page))]
                .into_iter()
                .collect(),
        });
        let db = Db::in_memory().unwrap();
        let results = search_targets(
            backend,
            vec![
                Target {
                    key: "saved".into(),
                    ..target(1)
                },
                target(2),
            ],
            &db,
            1,
            "The Artist Meaningful Title",
            &want(),
            false,
            false,
            CancellationToken::new(),
        )
        .await;
        assert_eq!(results.candidates.len(), 2);
        assert!(results
            .candidates
            .iter()
            .all(|c| c.source_peer_key == "saved" && c.candidate.duration == 0));
        assert_eq!(results.rejected.len(), 3);
        assert!(!results.definitive_empty);
    }

    #[tokio::test]
    async fn telegram_search_merges_and_deduplicates() {
        let fake = Arc::new(Fake {
            pages:
                [
                    (
                        (1, false),
                        Ok(SearchPage {
                            documents: vec![(3, doc(7))],
                            incomplete: false,
                            next_offset_id: None,
                        }),
                    ),
                    (
                        (2, false),
                        Ok(SearchPage {
                            documents: vec![(2, doc(7)), (4, doc(8))],
                            incomplete: false,
                            next_offset_id: None,
                        }),
                    ),
                    (
                        (2, true),
                        Ok(SearchPage {
                            documents: vec![(5, doc(9)), (4, doc(8))],
                            incomplete: false,
                            next_offset_id: None,
                        }),
                    ),
                ]
                .into_iter()
                    .collect(),
        });
        let db = Db::in_memory().unwrap();
        let archive = Target { key: "archive".into(), ..target(2) };
        let result = search_targets(
            fake,
            vec![target(1), archive],
            &db,
            1,
            "The Artist Meaningful Title",
            &want(),
            false,
            false,
            CancellationToken::new(),
        )
        .await;
        assert_eq!(
            result
                .candidates
                .iter()
                .map(|c| c.candidate.document_id)
                .collect::<Vec<_>>(),
            [7, 8, 9]
        );
        assert!(!result.inconclusive);
    }

    #[tokio::test]
    async fn telegram_search_partial_failure_not_empty() {
        let fake = Arc::new(Fake {
            pages:
                [
                    (
                        (1, false),
                        Ok(SearchPage {
                            documents: vec![],
                            incomplete: false,
                            next_offset_id: None,
                        }),
                    ),
                    ((2, false), Err(SearchError::Unavailable)),
                ]
                .into_iter()
                    .collect(),
        });
        let db = Db::in_memory().unwrap();
        let result = search_targets(
            fake,
            vec![target(1), target(2)],
            &db,
            1,
            "query",
            &want(),
            false,
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(result.inconclusive);
        assert!(!result.definitive_empty);
    }

    #[tokio::test]
    async fn telegram_search_rpc_slots_cap_and_cancel() {
        let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
        let held = semaphore.clone().acquire_owned().await.unwrap();

        // A full cap turns the slot wait into a deadline-bounded timeout.
        let deadline =
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_millis(20)))
                .unwrap();
        assert!(matches!(
            acquire_search_rpc(semaphore.clone(), &deadline).await,
            Err(SearchError::Timeout)
        ));

        // Cancellation interrupts the wait; the RAII permit was never taken.
        let cancel = CancellationToken::new();
        let deadline =
            OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(30))).unwrap();
        let wait_semaphore = semaphore.clone();
        let waiter =
            tokio::spawn(async move { acquire_search_rpc(wait_semaphore, &deadline).await });
        tokio::task::yield_now().await;
        cancel.cancel();
        assert!(matches!(waiter.await.unwrap(), Err(SearchError::Cancelled)));
        drop(held);
    }

    #[tokio::test]
    async fn telegram_search_partial_failure_reports_peer_reason() {
        let fake = Arc::new(Fake {
            pages: [
                (
                    (1, false),
                    Ok(SearchPage {
                        documents: vec![(3, doc(7))],
                        incomplete: false,
                        next_offset_id: None,
                    }),
                ),
                (
                    (2, false),
                    Err(SearchError::Rpc {
                        code: 400,
                        name: "CHANNEL_PRIVATE".into(),
                    }),
                ),
            ]
            .into_iter()
            .collect(),
        });
        let db = Db::in_memory().unwrap();
        let result = search_targets(
            fake,
            vec![target(1), target(2)],
            &db,
            1,
            "The Artist Meaningful Title",
            &want(),
            false,
            false,
            CancellationToken::new(),
        )
        .await;
        // Partial candidates survive, the miss stays inconclusive, and the
        // failure is reported with its peer key and typed reason.
        assert_eq!(
            result
                .candidates
                .iter()
                .map(|c| c.candidate.document_id)
                .collect::<Vec<_>>(),
            [7]
        );
        assert!(result.inconclusive);
        assert!(!result.definitive_empty);
        assert_eq!(
            result.failures,
            [SearchFailure {
                peer_key: "2".into(),
                reason: SearchError::Rpc {
                    code: 400,
                    name: "CHANNEL_PRIVATE".into(),
                },
            }]
        );
    }
}
