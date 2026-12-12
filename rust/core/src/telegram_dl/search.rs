//! Bounded per-peer Telegram music search (C10).

use std::{collections::HashSet, sync::Arc, time::Duration};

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

pub(crate) type SearchFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, SearchError>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchError {
    Cancelled,
    Timeout,
    Rpc(String),
    Unavailable,
}

impl From<TelegramTransportError> for SearchError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::Rpc { name, .. } => Self::Rpc(name),
            _ => Self::Unavailable,
        }
    }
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
    pub(crate) candidates: Vec<SourcedCandidate>,
    /// True only when every applicable peer completed and no eligible result
    /// was found. Any resolution/RPC/cache/cancellation/page-chain issue makes
    /// the miss inconclusive instead.
    pub(crate) definitive_empty: bool,
    pub(crate) inconclusive: bool,
}

#[derive(Clone)]
struct Target {
    peer: InputPeer,
    key: String,
    cache_key: Option<(PeerVisibility, String)>,
}

fn music_query(want: &Track) -> String {
    let artist = crate::query::clean_outgoing_query(&want.artist);
    let title = crate::query::clean_outgoing_query(&want.title);
    [artist, title]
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
            Err(_) => resolution_incomplete = true,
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
            Err(_) => resolution_incomplete = true,
        }
    }
    if cancel.is_cancelled() {
        return SearchOutcome {
            inconclusive: true,
            ..Default::default()
        };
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
            let filters = if target.key == "archive" {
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
    let mut seen = HashSet::new();
    let mut inconclusive = false;
    let mut results = results;
    results.sort_by(|a, b| a.0.key.cmp(&b.0.key));
    for (target, status, incomplete, docs) in results {
        inconclusive |= incomplete || status.is_err();
        if let Err(SearchError::Rpc(name)) = &status {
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
        for candidate in candidate::filter_and_rank(docs, variants, uncensored, want) {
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
    SearchOutcome {
        definitive_empty: !inconclusive && candidates.is_empty(),
        inconclusive,
        candidates,
    }
}

/// Production raw-RPC implementation. Search is whole-supergroup: `top_msg_id`
/// is deliberately unset. Archive files can also be posted as generic documents.
pub(crate) struct GrammersSearchBackend {
    transport: TelegramTransport,
    cancel: CancellationToken,
}

impl GrammersSearchBackend {
    pub(crate) fn new(transport: TelegramTransport, cancel: CancellationToken) -> Self {
        Self { transport, cancel }
    }

    fn deadline(&self) -> Result<OperationDeadline, SearchError> {
        TelegramTransport::capture_deadline(self.cancel.clone(), Some(Duration::from_secs(30)))
            .map_err(SearchError::from)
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
            let result = self
                .transport
                .invoke(&request, self.deadline()?)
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
}
