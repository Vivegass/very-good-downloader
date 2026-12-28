//! Очередь загрузок — общая для окна на ПК (`vgd-gui`) и Android (фоновая служба).
//!
//! Карточки (`Job`) в порядке очереди; рабочие нити берут из неё ссылки и качают через `Downloader`:
//! - основная нить — всё по порядку;
//! - вторая нить (`side`) — только небольшая музыка (`music::is_small_music`), пока основная занята;
//! - пауза = отмена текущего процесса с пометкой «ради паузы»: «продолжить» ставит ссылку обратно,
//!   скачанное пропускается по архиву, недокачанный `.part` yt-dlp продолжает;
//! - порядок — `move_job`; очередь нитей пересобирается из карточек в `sync`.
//!
//! Нити не трогают карточки: они шлют `Event` в `sink`, а хозяин очереди (окно или служба) передаёт
//! событие в `handle` в своей нити. Так окну на ПК не нужен замок на каждый кадр; на Android то же
//! делает `Runner` (своя нить-насос + слушатель).
//!
//! Фоновый режим ПК (`--background`, ссылки из браузера без окна): заявки `POST /add` смотрят на
//! состояние своих карточек через `ticket_state`.

pub mod batch;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::downloader::{CancelHandle, CascadeAttempt, DlError, Downloader, Progress};
use crate::i18n::tr;
use crate::settings::{JobOpts, Settings};
use crate::tr_format;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Queued,
    Running,
    Paused,
    Done,
    Error,
    Cancelled,
}

impl State {
    /// Ещё не закончена: ждёт, качается или на паузе.
    pub fn is_active(self) -> bool {
        matches!(self, State::Queued | State::Running | State::Paused)
    }
}

/// Карточка загрузки.
#[derive(Clone, Debug)]
pub struct Job {
    pub batch: batch::Batch,
    pub id: u64,
    pub url: String,
    pub title: String,
    /// "queued", "info", "video", …, "done", "error", "cancel", "paused"
    pub stage: String,
    pub item: String,
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub message: String,
    pub files: Vec<String>,
    pub state: State,
    pub error: String,
    /// важная подсказка от загрузчика (например, про 100 треков Spotify)
    pub notice: String,
    /// фрагмент / только звук / параметры подписки / пресет
    pub opts: JobOpts,
    /// загрузка из подписки (её ссылка)
    pub sub_url: Option<String>,
    /// превью / обложка (ссылка), если загрузчик её узнал
    pub thumb: String,
    /// попытки источников каскада (музыка): «soulseek: спектр фейк → trackers: OK»
    pub cascade: Vec<CascadeAttempt>,
}

/// Что сообщают рабочие нити.
#[derive(Clone, Debug)]
pub enum Event {
    Progress(u64, Progress),
    /// Worker events carry an attempt token so late events from a previous retry are ignored.
    AttemptStarted(u64, u64),
    AttemptProgress(u64, u64, Progress),
    Log(String),
    /// id, чем закончилось, файлы, ошибка
    Finish(u64, State, Vec<String>, Option<String>),
    AttemptFinish(u64, u64, State, Vec<String>, Option<String>),
    AttemptReviewRequired(u64, u64, Vec<String>),
    AttemptDeferred(u64, u64, Vec<String>, Option<u32>),
    /// нить закончила работу (очередь пуста или всё остановлено)
    Idle,
    IdleWorker(bool, u64),
}

/// Куда нити шлют события. Окно ещё и перерисовывается по каждому.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// Что значит событие для хозяина очереди (после `handle`).
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// карточка обновилась
    Progress(u64),
    /// строка для журнала
    Log(String),
    /// загрузка закончилась — состояние в `job(id)`
    Finished(u64),
    /// нить остановилась; если в очереди что-то осталось — уже запущена снова
    Idle,
}

/// Состояние заявки из браузера / Spotify (`GET /status`) или уведомления на телефоне.
#[derive(Clone, Debug, PartialEq)]
pub enum TicketState {
    /// что-то качается: процент текущей
    Running(f32),
    /// ждёт или на паузе
    Queued,
    /// закончилась: что-то скачано или всё уже было
    Done(String),
    Error(String),
}

/// Общее между очередью и рабочими нитями.
#[derive(Default)]
struct Shared {
    /// ждут загрузки, в порядке карточек (пересобирается в `sync`)
    queue: VecDeque<(u64, String, JobOpts, bool, batch::Batch)>,
    /// что качается сейчас: основная нить и нить для небольшой музыки
    current: Vec<(u64, u64, CancelHandle)>,
    next_attempt: u64,
    /// взяты нитями, но карточка ещё «в очереди» (первое событие не дошло до `handle`):
    /// `sync` не должен ставить их в очередь второй раз — иначе одна ссылка качается дважды
    taken: HashSet<u64>,
    settings: Settings,
    stop_all: bool,
}

pub struct Queue {
    pub jobs: Vec<Job>,
    next_id: u64,
    shared: Arc<Mutex<Shared>>,
    worker: Option<JoinHandle<()>>,
    /// вторая нить: небольшая музыка, пока основная занята длинной загрузкой
    side_worker: Option<JoinHandle<()>>,
    /// загрузки, которые останавливаем ради паузы (а не отмены)
    pausing: HashSet<u64>,
    /// Jobs paused by a system lifecycle event, not by an explicit user action.
    /// Value is true when resume arrived before the stopping attempt finished.
    system_paused: HashMap<u64, bool>,
    deferred_until: HashMap<u64, (Option<std::time::Instant>, Option<u64>, bool)>,
    current_attempt: HashMap<u64, u64>,
    worker_cycle: u64,
    side_cycle: u64,
    /// URL удалённых Running-карточек: кэш очищается только после Finish рабочей нити.
    cleanup_pending: HashMap<u64, String>,
    sink: Sink,
}

impl Queue {
    pub fn new(settings: Settings, sink: Sink) -> Self {
        Queue {
            jobs: Vec::new(),
            next_id: 1,
            shared: Arc::new(Mutex::new(Shared {
                settings,
                ..Default::default()
            })),
            worker: None,
            side_worker: None,
            pausing: HashSet::new(),
            system_paused: HashMap::new(),
            deferred_until: HashMap::new(),
            current_attempt: HashMap::new(),
            worker_cycle: 0,
            side_cycle: 0,
            cleanup_pending: HashMap::new(),
            sink,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Общий кэш повторяющихся карточек живёт, пока хотя бы одна из них активна.
    fn cache_to_cleanup(&self, id: u64, url: &str) -> Option<String> {
        (!self
            .jobs
            .iter()
            .any(|j| j.id != id && j.url == url && j.state.is_active()))
        .then(|| url.to_string())
    }

    fn cleanup_owner(&self, id: u64, url: String) {
        let Some(owner) = self.cache_to_cleanup(id, &url) else {
            return;
        };
        #[cfg(all(feature = "p2p", not(test)))]
        crate::p2p::cleanup_owner_async(owner);
        #[cfg(any(not(feature = "p2p"), test))]
        let _ = owner;
    }

    /// Настройки для следующих загрузок (текущая докачается со старыми).
    pub fn set_settings(&self, s: Settings) {
        self.lock().settings = s;
    }

    pub fn job(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    /// Поставить ссылку в очередь (не запускает — см. `start`). `title` — своё название карточки
    /// (подписка); иначе название списка треков из браузера или сама ссылка.
    pub fn add(
        &mut self,
        url: String,
        opts: JobOpts,
        sub_url: Option<String>,
        title: Option<String>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Job {
            batch: batch::Batch::default(),
            id,
            // Список треков из браузера: вместо «vgdlist:C:\…» — название плейлиста.
            title: title
                .or_else(|| crate::music::list_title(&url))
                .unwrap_or_else(|| url.clone()),
            url,
            stage: "queued".into(),
            item: String::new(),
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            message: String::new(),
            files: Vec::new(),
            state: State::Queued,
            error: String::new(),
            notice: String::new(),
            opts,
            sub_url,
            thumb: String::new(),
            cascade: Vec::new(),
        });
        self.sync();
        id
    }

    /// Очередь для рабочих нитей — ссылки «в очереди» в порядке карточек.
    pub fn sync(&mut self) {
        let mut sh = self.lock();
        let q: VecDeque<_> = self
            .jobs
            .iter()
            .filter(|j| j.state == State::Queued && !sh.taken.contains(&j.id))
            .map(|j| (j.id, j.url.clone(), j.opts.clone(), j.sub_url.is_some(), j.batch.clone()))
            .collect();
        sh.queue = q;
    }

    /// Идёт загрузка (в любой из двух нитей).
    pub fn busy(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
            || self.side_worker.as_ref().is_some_and(|w| !w.is_finished())
    }

    /// Есть ли что-то в очереди или в работе.
    pub fn active(&self) -> bool {
        self.jobs
            .iter()
            .any(|j| matches!(j.state, State::Queued | State::Running))
    }

    /// Запустить нити, если есть что качать.
    pub fn start(&mut self) {
        if self.lock().queue.is_empty() {
            return;
        }
        if !self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            self.lock().stop_all = false;
            self.worker_cycle = self.worker_cycle.wrapping_add(1).max(1);
            let cycle = self.worker_cycle;
            let (shared, sink) = (self.shared.clone(), self.sink.clone());
            self.worker = Some(std::thread::spawn(move || work(shared, sink, false, cycle)));
        }
        // Небольшую музыку качаем рядом с основной нитью, не дожидаясь очереди.
        let side_busy = self.side_worker.as_ref().is_some_and(|w| !w.is_finished());
        let small = self
            .lock()
            .queue
            .iter()
            .any(|(_, u, ..)| crate::music::is_small_music(u));
        if !side_busy && small {
            self.side_cycle = self.side_cycle.wrapping_add(1).max(1);
            let cycle = self.side_cycle;
            let (shared, sink) = (self.shared.clone(), self.sink.clone());
            self.side_worker = Some(std::thread::spawn(move || work(shared, sink, true, cycle)));
        }
    }

    // Linearize removal with worker claim. Signal synchronously, reap children outside the lock.
    fn withdraw(&self, id: u64) -> bool {
        let mut sh = self.lock();
        sh.queue.retain(|(queued, ..)| *queued != id);
        let Some((_, _, handle)) = sh.current.iter().find(|(cid, _, _)| *cid == id) else {
            return false;
        };
        if !handle.is_cancelled() {
            handle.request_cancel();
            let handle = handle.clone();
            drop(sh);
            std::thread::spawn(move || handle.cancel());
        }
        true
    }

    /// Отменить. true — отменяется идущая загрузка (закончится событием `Finish`).
    pub fn cancel(&mut self, id: u64) -> bool {
        // Cancellation ends the job, not the indefinite Telegram hold.
        if self.deferred_epoch(id) != Some(None) { self.deferred_until.remove(&id); }
        self.system_paused.remove(&id);
        let claimed = self.withdraw(id);
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else {
            return false;
        };
        let url = j.url.clone();
        match j.state {
            State::Queued if claimed => {
                self.pausing.remove(&id);
                true
            }
            State::Queued | State::Paused => {
                self.current_attempt.remove(&id);
                j.state = State::Cancelled;
                j.stage = "cancel".into();
                j.message.clear();
                self.sync();
                self.cleanup_owner(id, url);
                false
            }
            State::Running => {
                // Физическое удаление только после Finish: рабочая нить ещё пишет в кэш.
                self.pausing.remove(&id);
                claimed
            }
            _ => false,
        }
    }

    /// Пауза: ссылка остаётся на своём месте, «продолжить» докачает с того же места
    /// (скачанное пропустится по архиву, недокачанный файл yt-dlp продолжит).
    pub fn pause(&mut self, id: u64) {
        // An explicit pause takes ownership of the state from a prior system pause.
        self.system_paused.remove(&id);
        let is_claimed = self.withdraw(id);
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else {
            return;
        };
        match j.state {
            State::Queued if is_claimed => {
                j.message = tr("ставлю на паузу…", "pausing…").into();
                self.pausing.insert(id);
            }
            State::Queued => {
                j.state = State::Paused;
                j.stage = "paused".into();
                self.sync();
            }
            State::Running => {
                j.message = tr("ставлю на паузу…", "pausing…").into();
                self.pausing.insert(id);
            }
            _ => {}
        }
    }

    /// Поставить на паузу всё (на Android — по `onTimeout` службы): ждущие и идущие.
    pub fn pause_all(&mut self) {
        self.system_paused.clear();
        let ids: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| matches!(j.state, State::Queued | State::Running))
            .map(|j| j.id)
            .collect();
        for id in ids {
            self.pause(id);
        }
    }

    /// Pause active jobs for a system lifecycle event (for example Android timeout).
    /// These pauses can be resumed as a group without resuming user-paused jobs.
    pub fn pause_system(&mut self) {
        // A second interruption supersedes any deferred system resume.
        for pending in self.system_paused.values_mut() {
            *pending = false;
        }
        let ids: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| matches!(j.state, State::Queued | State::Running))
            .map(|j| j.id)
            .collect();
        for id in ids {
            if self.pausing.contains(&id) || !self.recoverable(id) {
                continue;
            }
            self.pause(id);
            if self
                .job(id)
                .is_some_and(|j| j.state == State::Paused || j.state == State::Running)
                || self.pausing.contains(&id)
            {
                self.system_paused.insert(id, false);
            }
        }
    }

    /// Resume only jobs paused by `pause_system`; any explicit user action invalidates
    /// that job's system-pause marker.
    pub fn resume_system(&mut self) {
        let ids: Vec<u64> = self.system_paused.keys().copied().collect();
        for id in ids {
            if self.pausing.contains(&id) {
                self.system_paused.insert(id, true);
            } else if self.job(id).is_some_and(|j| j.state == State::Paused) {
                self.resume(id);
            }
        }
    }

    /// Live projection for UI snapshots. Expiry permits manual resume only.
    pub fn wait_message(&self, id: u64) -> Option<String> {
        let (until, _, review) = self.deferred_until.get(&id)?;
        if *review { return Some(DlError::ReviewRequired.to_string()); }
        let retry_after = match until {
            None => None,
            Some(end) => {
                let left = end.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() { return None; }
                Some(left.as_secs_f64().ceil() as u32)
            }
        };
        Some(DlError::Deferred { retry_after }.to_string())
    }

    /// Outer None is an ordinary job; inner None means indefinite wait.
    pub fn review_required(&self, id: u64) -> bool {
        self.deferred_until.get(&id).is_some_and(|x| x.2)
    }

    pub fn deferred_epoch(&self, id: u64) -> Option<Option<u64>> {
        self.deferred_until.get(&id).map(|v| v.1)
    }

    #[cfg(feature = "p2p")]
    pub fn restore_deferred(&mut self, id: u64, hold: crate::telegram_dl::Hold) {
        use crate::telegram_dl::Hold;
        let previous = match self.deferred_epoch(id) {
            Some(None) if self.review_required(id) => Hold::NeedsReview,
            Some(None) => Hold::Unknown,
            Some(Some(end)) => Hold::KnownUntil(end),
            None => Hold::Clear,
        };
        let hold = previous.merge(hold);
        self.pause(id);
        let retry_after = hold.remaining();
        let epoch = match hold {
            Hold::KnownUntil(t) => Some(t),
            Hold::Clear => Some(0),
            _ => None,
        };
        let until = retry_after.and_then(|s| std::time::Instant::now()
            .checked_add(std::time::Duration::from_secs(u64::from(s))));
        self.deferred_until.insert(id, (until, epoch, hold == Hold::NeedsReview));
        let message = self.wait_message(id);
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.stage = "wait".into();
            job.message = message.unwrap_or_default();
        }
    }

    pub fn resume(&mut self, id: u64) {
        if self.wait_message(id).is_some() { return; }
        self.deferred_until.remove(&id);
        self.system_paused.remove(&id);
        if let Some(j) = self
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.state == State::Paused)
        {
            j.state = State::Queued;
            j.stage = "queued".into();
            // Force is reserved for explicit music submissions, not resume.
            if crate::music::is_music_url(&j.url) || j.batch.totals().is_some() {
                j.opts.force_redownload = false;
            }
            j.message.clear();
        }
        self.sync();
        self.start();
    }

    /// Сдвинуть ждущую карточку вверх (-1) или вниз (+1) — мимо ближайшей другой ждущей
    /// («в очереди» или «на паузе»): иначе обмен с готовой или идущей карточкой ничего не меняет
    /// в порядке загрузки.
    pub fn move_job(&mut self, id: u64, dir: i32) {
        let waiting = |j: &Job| matches!(j.state, State::Queued | State::Paused);
        let Some(i) = self.jobs.iter().position(|j| j.id == id) else {
            return;
        };
        if !waiting(&self.jobs[i]) {
            return;
        }
        let k = if dir < 0 {
            self.jobs[..i].iter().rposition(waiting)
        } else {
            self.jobs[i + 1..]
                .iter()
                .position(waiting)
                .map(|k| k + i + 1)
        };
        if let Some(k) = k {
            self.jobs.swap(i, k);
            self.sync();
        }
    }

    /// Новый порядок карточек (перетаскивание): `ids` — как на экране; неизвестные id пропускаются,
    /// карточки, которых нет в `ids`, остаются в конце в прежнем порядке.
    pub fn reorder(&mut self, ids: &[u64]) {
        let mut rest = std::mem::take(&mut self.jobs);
        let mut out = Vec::with_capacity(rest.len());
        for id in ids {
            if let Some(i) = rest.iter().position(|j| j.id == *id) {
                out.push(rest.remove(i));
            }
        }
        out.extend(rest);
        self.jobs = out;
        self.sync();
    }

    pub fn remove(&mut self, id: u64) {
        self.deferred_until.remove(&id);
        self.system_paused.remove(&id);
        self.current_attempt.remove(&id);
        let Some(job) = self.jobs.iter().find(|j| j.id == id) else {
            return;
        };
        let (state, url) = (job.state, job.url.clone());
        let claimed = self.withdraw(id);
        if state == State::Running || claimed {
            self.pausing.remove(&id);
            self.cleanup_pending.insert(id, url);
        } else {
            self.cleanup_owner(id, url);
        }
        self.jobs.retain(|j| j.id != id);
        self.sync();
    }

    /// Повторить отменённую или упавшую загрузку: скачанное раньше пропустится по архиву.
    pub fn retry(&mut self, id: u64) {
        if self.wait_message(id).is_some() { return; }
        if !self
            .job(id)
            .is_some_and(|j| matches!(j.state, State::Error | State::Cancelled))
        {
            return;
        }
        self.system_paused.remove(&id);
        self.current_attempt.remove(&id);
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            let initialized_batch = j.batch.totals().is_some();
            // A music attempt can fail or be cancelled before opening its
            // journal. Retry must still use ordinary disk/history checks.
            if crate::music::is_music_url(&j.url) || initialized_batch {
                j.opts.force_redownload = false;
            }
            if initialized_batch {
                j.batch = j.batch.retry_view();
            }
            j.state = State::Queued;
            j.stage = "queued".into();
            j.error.clear();
            j.notice.clear();
            j.message.clear();
            j.percent = 0.0;
            j.files.clear();
            j.cascade.clear(); // у нового захода своя цепочка попыток
        }
        self.sync();
        self.start();
    }

    /// Убрать законченные карточки и их P2P-кэш, если его не использует активная копия URL.
    pub fn clear_done(&mut self) {
        let removed: Vec<(u64, String)> = self
            .jobs
            .iter()
            .filter(|j| !j.state.is_active())
            .map(|j| (j.id, j.url.clone()))
            .collect();
        self.jobs.retain(|j| j.state.is_active());
        for (id, url) in removed {
            self.cleanup_owner(id, url);
        }
    }

    /// Остановить всё (выход из программы): очередь пустеет, идущие загрузки отменяются.
    pub fn stop_all(&mut self) {
        // A late Finish must not restart a worker during shutdown.
        for pending in self.system_paused.values_mut() {
            *pending = false;
        }
        let mut sh = self.lock();
        sh.stop_all = true;
        sh.queue.clear();
        let current = sh.current.clone();
        drop(sh);
        for (_, _, c) in current {
            if !c.is_cancelled() {
                c.request_cancel();
                std::thread::spawn(move || c.cancel());
            }
        }
    }

    /// Применить событие от рабочей нити к карточкам.
    pub fn handle(&mut self, ev: Event) -> Outcome {
        match ev {
            Event::AttemptStarted(id, attempt) => {
                if self.current_attempt.get(&id).is_some_and(|&n| n >= attempt) {
                    return Outcome::Progress(id);
                }
                if let Some(j) = self
                    .jobs
                    .iter_mut()
                    .find(|j| j.id == id && matches!(j.state, State::Queued | State::Running))
                {
                    self.current_attempt.insert(id, attempt);
                    j.state = State::Running;
                }
                Outcome::Progress(id)
            }
            Event::AttemptProgress(id, attempt, p) => {
                if self.current_attempt.get(&id) != Some(&attempt) {
                    return Outcome::Progress(id);
                }
                self.apply_progress(id, p);
                Outcome::Progress(id)
            }
            Event::Progress(id, p) => {
                self.apply_progress(id, p);
                Outcome::Progress(id)
            }
            Event::Log(m) => Outcome::Log(m),
            event @ (Event::AttemptDeferred(..) | Event::AttemptReviewRequired(..)) => {
                let (id, attempt, files, retry_after, review) = match event {
                    Event::AttemptDeferred(id, n, files, delay) => (id,n,files,delay.filter(|s| *s > 0),false),
                    Event::AttemptReviewRequired(id,n,files) => (id,n,files,None,true),
                    _ => unreachable!(),
                };
                let current = self.current_attempt.get(&id) == Some(&attempt);
                let caller_cancelled = current &&
                    !self.pausing.contains(&id) && !self.system_paused.contains_key(&id) &&
                    self.lock().current.iter().any(|(cid, n, handle)| (*cid, *n) == (id, attempt) && handle.is_cancelled());
                if !current || caller_cancelled {
                    return self.handle(Event::AttemptFinish(id, attempt, State::Cancelled, files, None));
                }
                self.system_paused.remove(&id);
                let until = retry_after.and_then(|seconds| std::time::Instant::now()
                    .checked_add(std::time::Duration::from_secs(u64::from(seconds))));
                let result = self.handle(Event::AttemptFinish(id, attempt, State::Paused, files, None));
                if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id && job.state == State::Paused) {
                    job.stage = "wait".into();
                    job.message = if review { DlError::ReviewRequired } else { DlError::Deferred { retry_after } }.to_string();
                    let epoch = retry_after.and_then(|s| std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).ok()
                        .map(|d| d.as_secs() + u64::from(s) + u64::from(d.subsec_nanos() != 0)));
                    self.deferred_until.insert(id, (until, epoch, review));
                }
                result
            }
            Event::AttemptFinish(id, attempt, state, files, err) => {
                {
                    let mut sh = self.lock();
                    sh.current.retain(|(cid, n, _)| (*cid, *n) != (id, attempt));
                    if !sh.current.iter().any(|(cid, _, _)| *cid == id) {
                        sh.taken.remove(&id);
                    }
                }
                if self.current_attempt.get(&id) != Some(&attempt) {
                    if self.cleanup_pending.contains_key(&id) {
                        return self.apply_finish(id, state, files, err);
                    }
                    return Outcome::Progress(id);
                }
                self.current_attempt.remove(&id);
                self.apply_finish(id, state, files, err)
            }
            Event::Finish(id, state, files, err) => self.apply_finish(id, state, files, err),
            Event::Idle => {
                // A worker can report Idle just before its JoinHandle becomes finished.
                // Replacing the handle here starts a fresh cycle when queued work arrived
                // during the worker's final transition.
                if self.jobs.iter().any(|j| j.state == State::Queued) {
                    self.start();
                }
                Outcome::Idle
            }
            Event::IdleWorker(side, cycle) => {
                let has_work = self
                    .lock()
                    .queue
                    .iter()
                    .any(|(_, url, ..)| !side || crate::music::is_small_music(url));
                if has_work {
                    self.restart_idle_worker(side, cycle);
                }
                Outcome::Idle
            }
        }
    }

    fn apply_progress(&mut self, id: u64, p: Progress) {
        if self.pausing.contains(&id) || !p.percent.is_finite() {
            return;
        }
        if let Some(j) = self
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.state == State::Running)
        {
            // ссылка вместо названия (видео уже скачано раньше) не затирает настоящее название
            if !p.title.is_empty() && !(p.title.starts_with("http") && !j.title.starts_with("http"))
            {
                j.title = p.title.clone();
            }
            j.stage = p.stage.clone();
            j.item = p.item.clone();
            j.percent = p.percent.clamp(0.0, 100.0);
            j.speed = p.speed.clone();
            j.eta = p.eta.clone();
            j.message = p.message.clone();
            if !p.notice.is_empty() {
                j.notice = p.notice.clone();
            }
            if !p.thumb.is_empty() {
                j.thumb = p.thumb.clone();
            }
            // Цепочка попыток трека: у плейлиста остаётся последний трек (честно и не смешано);
            // пустой каскад (видео, финальное «готово») карточку не затирает.
            if !p.cascade.is_empty() {
                j.cascade = p.cascade.clone();
            }
        }
    }

    fn apply_finish(
        &mut self,
        id: u64,
        state: State,
        files: Vec<String>,
        err: Option<String>,
    ) -> Outcome {
        // Остановили ради паузы — карточка «на паузе», а не «отменено».
        let state = if self.pausing.remove(&id) && matches!(state, State::Cancelled | State::Error) {
            State::Paused
        } else {
            state
        };
        let removed_url = self.cleanup_pending.remove(&id);
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.state = state;
            j.stage = match state {
                State::Done => "done",
                State::Error => "error",
                State::Paused => "paused",
                _ => "cancel",
            }
            .into();
            j.percent = if state == State::Done { 100.0 } else { 0.0 };
            j.speed.clear();
            j.eta.clear();
            j.item.clear();
            j.message = if state == State::Done {
                if files.is_empty() {
                    tr("уже скачано раньше", "already downloaded").into()
                } else {
                    tr_format!("файлов: {}", "files: {}", files.len())
                }
            } else {
                String::new()
            };
            j.files = files;
            j.error = err
                .map(|e| e.lines().next().unwrap_or("").chars().take(200).collect())
                .unwrap_or_default();
        }
        let removed = removed_url.is_some();
        let url = removed_url.or_else(|| self.job(id).map(|j| j.url.clone()));
        if state != State::Paused && (removed || matches!(state, State::Done | State::Cancelled)) {
            if let Some(url) = url {
                self.cleanup_owner(id, url);
            }
        }
        if state != State::Paused {
            self.system_paused.remove(&id);
        } else if self.system_paused.get(&id) == Some(&true) {
            self.resume(id);
            return Outcome::Progress(id);
        }
        Outcome::Finished(id)
    }

    fn restart_idle_worker(&mut self, side: bool, cycle: u64) {
        // Taking a finished worker handle detaches only its already-exiting thread. The
        // newly spawned worker consumes the queue under the same Shared mutex.
        let current_cycle = if side {
            self.side_cycle
        } else {
            self.worker_cycle
        };
        if cycle != current_cycle {
            return;
        }
        let next_cycle = cycle.wrapping_add(1).max(1);
        if side {
            self.side_cycle = next_cycle;
        } else {
            self.worker_cycle = next_cycle;
        }
        let slot = if side {
            &mut self.side_worker
        } else {
            &mut self.worker
        };
        slot.take();
        let (shared, sink) = (self.shared.clone(), self.sink.clone());
        *slot = Some(std::thread::spawn(move || {
            work(shared, sink, side, next_cycle)
        }));
    }

    pub fn is_system_paused(&self, id: u64) -> bool {
        self.system_paused.contains_key(&id)
    }

    pub fn recoverable(&self, id: u64) -> bool {
        self.is_system_paused(id)
            || (!self.pausing.contains(&id)
                && self
                    .job(id)
                    .is_some_and(|j| matches!(j.state, State::Queued | State::Running))
                && !self
                    .lock()
                    .current
                    .iter()
                    .any(|(cid, _, c)| *cid == id && c.is_cancelled()))
    }

    /// Состояние группы карточек (заявка из браузера: несколько ссылок).
    pub fn ticket_state(&self, ids: &[u64]) -> TicketState {
        let mine: Vec<&Job> = self.jobs.iter().filter(|j| ids.contains(&j.id)).collect();
        if let Some(j) = mine.iter().find(|j| j.state == State::Running) {
            return TicketState::Running(j.percent);
        }
        if mine
            .iter()
            .any(|j| matches!(j.state, State::Queued | State::Paused))
        {
            return TicketState::Queued;
        }
        if mine.len() != ids.len() || mine.iter().any(|j| j.batch.totals().is_some_and(|t| t.successful < t.total)) {
            return TicketState::Error(tr("не все позиции получены", "incomplete collection").into());
        }
        let files: usize = mine.iter().map(|j| j.files.len()).sum();
        match mine.iter().find(|j| j.state == State::Error) {
            Some(j) if files == 0 => TicketState::Error(j.error.clone()),
            _ if mine.iter().all(|j| j.state == State::Cancelled) => {
                TicketState::Error(tr("отменено", "canceled").into())
            }
            _ if files == 0 => {
                TicketState::Done(tr("уже было скачано раньше", "already downloaded").into())
            }
            _ => TicketState::Done(tr_format!("файлов: {}", "files: {}", files)),
        }
    }
}

/// Рабочая нить: берёт ссылки из очереди, пока они есть.
// Only this attempt's observed Telegram hold may accompany cancellation.
// The existing typed event consumer decides if the caller explicitly
// cancelled (terminal) or paused the job (hold, no automatic re-admission).
fn cancelled_attempt_event(
    id: u64, attempt: u64, files: Vec<String>, message: String, cancel: &CancelHandle,
) -> Event {
    #[cfg(feature = "p2p")]
    if cancel.is_cancelled() {
        use crate::telegram_dl::Hold;
        let hold = cancel.telegram_hold();
        match (hold, hold.remaining()) {
            (Hold::Unknown, _) => return Event::AttemptDeferred(id, attempt, files, None),
            (Hold::NeedsReview, _) | (Hold::KnownUntil(_), None) =>
                return Event::AttemptReviewRequired(id, attempt, files),
            (Hold::KnownUntil(_), Some(seconds)) if seconds > 0 =>
                return Event::AttemptDeferred(id, attempt, files, Some(seconds)),
            _ => {},
        }
    }
    let _ = (files, cancel);
    Event::AttemptFinish(
        id, attempt, State::Cancelled, Vec::new(),
        if message.is_empty() { None } else { Some(message) },
    )
}

fn work(shared: Arc<Mutex<Shared>>, sink: Sink, side: bool, cycle: u64) {
    let lock = || shared.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let (id, attempt, url, mut dl) = {
            let mut sh = lock();
            if sh.stop_all {
                break;
            }
            let pos = if side {
                sh.queue
                    .iter()
                    .position(|(_, u, ..)| crate::music::is_small_music(u))
            } else if sh.queue.is_empty() {
                None
            } else {
                Some(0)
            };
            match pos.and_then(|i| sh.queue.remove(i)) {
                // Общие настройки → пресет → свои значения ссылки.
                Some((id, url, opts, subscription, batch)) => {
                    sh.taken.insert(id);
                    sh.next_attempt = sh.next_attempt.wrapping_add(1).max(1);
                    let attempt = sh.next_attempt;
                    let (psink, lsink) = (sink.clone(), sink.clone());
                    let mut dl = Downloader::new(
                        sh.settings.for_job(&opts),
                        Arc::new(move |p: &Progress| {
                            psink(Event::AttemptProgress(id, attempt, p.clone()))
                        }),
                        Arc::new(move |m: String| lsink(Event::Log(m))),
                    );
                    dl.batch = Some(batch);
                    dl.opts = opts;
                    dl.queued_subscription = Some(subscription);
                    sh.current.push((id, attempt, dl.cancel_handle()));
                    (id, attempt, url, dl)
                }
                None => break,
            }
        };
        sink(Event::AttemptStarted(id, attempt));
        let ev = match dl.run(&url) {
            Ok(files) => match dl.batch.as_ref().and_then(batch::Batch::totals) {
                Some(t) if t.successful != t.total => Event::AttemptFinish(
                    id, attempt, State::Error, files,
                    Some(tr_format!("получено {} из {}", "received {} of {}", t.successful, t.total))),
                _ => Event::AttemptFinish(id, attempt, State::Done, files, None),
            },
            Err(DlError::Cancelled(m)) => {
                if !m.is_empty() {
                    sink(Event::Log(m.clone()));
                }
                cancelled_attempt_event(id, attempt, dl.completed_files(), m, &dl.cancel_handle())
            }
            Err(DlError::ReviewRequired) => {
                sink(Event::Log(DlError::ReviewRequired.to_string()));
                Event::AttemptReviewRequired(id, attempt, dl.completed_files())
            }
            Err(e @ DlError::Deferred { retry_after }) => {
                sink(Event::Log(e.to_string()));
                Event::AttemptDeferred(id, attempt, dl.completed_files(), retry_after)
            }
            Err(DlError::Failed(m)) => {
                sink(Event::Log(tr_format!(
                    "Ошибка ({url}): {m}",
                    "error ({url}): {m}"
                )));
                Event::AttemptFinish(id, attempt, State::Error, Vec::new(), Some(m))
            }
        };
        // Keep the claim until the event consumer has updated the card. Otherwise
        // a concurrent sync() can enqueue an already finished download again.
        sink(ev);
    }
    sink(Event::IdleWorker(side, cycle));
}

// ---------- очередь со своей нитью-насосом (Android, консоль) ----------

/// Очередь, которая сама применяет события нитей: хозяину не нужен цикл окна.
/// `listener` вызывается после каждого события (из нити-насоса) — обновить уведомление, экран.
pub struct Runner {
    queue: Arc<Mutex<Queue>>,
    pump: Option<JoinHandle<()>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

pub type Listener = Arc<dyn Fn(&Outcome, &Queue) + Send + Sync>;

impl Runner {
    pub fn new(settings: Settings, listener: Listener) -> Self {
        let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
        let sink: Sink = Arc::new(move |e| {
            let _ = tx.send(e);
        });
        let queue = Arc::new(Mutex::new(Queue::new(settings, sink)));
        // Keep only a weak reference in the pump. Otherwise Queue -> Sink -> channel
        // and pump -> Queue form a cycle, preventing Runner shutdown.
        let q = Arc::downgrade(&queue);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopping = stop.clone();
        let pump = std::thread::spawn(move || {
            for ev in rx {
                if stopping.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                let Some(q) = q.upgrade() else { break };
                let mut g = q.lock().unwrap_or_else(|e| e.into_inner());
                let out = g.handle(ev);
                listener(&out, &g);
            }
        });
        Runner {
            queue,
            pump: Some(pump),
            stop,
        }
    }

    pub fn shutdown(&mut self) {
        let Some(pump) = self.pump.take() else { return };
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        let same = pump.thread().id() == std::thread::current().id();
        if same {
            return;
        }
        self.with(|q| {
            q.stop_all();
            (q.sink)(Event::Idle);
        });
        if pump.join().is_err() {
            eprintln!("Runner: pump");
        }
    }

    /// Доступ к очереди (добавить, пауза, порядок…). Замок держать недолго.
    pub fn with<T>(&self, f: impl FnOnce(&mut Queue) -> T) -> T {
        let mut g = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g)
    }

    /// Карточки (копия).
    pub fn jobs(&self) -> Vec<Job> {
        self.with(|q| q.jobs.clone())
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Queue {
        Queue::new(Settings::default(), Arc::new(|_| {}))
    }

    fn queued_urls(q: &Queue) -> Vec<String> {
        q.shared
            .lock()
            .unwrap()
            .queue
            .iter()
            .map(|(_, u, ..)| u.clone())
            .collect()
    }

    // Keep both worker slots occupied by inert test threads. Calling retry or
    // resume still runs the real queue/sync/start logic but cannot start a
    // downloader (including the small-music side worker).
    fn with_parked_workers(check: impl FnOnce(&mut Queue)) {
        let mut q = quiet();
        let (main_tx, main_rx) = channel::<()>();
        let (side_tx, side_rx) = channel::<()>();
        q.worker = Some(std::thread::spawn(move || {
            let _ = main_rx.recv();
        }));
        q.side_worker = Some(std::thread::spawn(move || {
            let _ = side_rx.recv();
        }));
        check(&mut q);
        drop((main_tx, side_tx));
        q.worker.take().unwrap().join().unwrap();
        q.side_worker.take().unwrap().join().unwrap();
    }

    fn assert_queued_force(q: &Queue, id: u64, expected: bool) {
        let job = q.job(id).unwrap();
        assert_eq!(job.state, State::Queued);
        assert_eq!(job.opts.force_redownload, expected);
        let shared = q.lock();
        let (_, _, opts, _, _) = shared.queue.iter().find(|(i, ..)| *i == id).unwrap();
        assert_eq!(opts.force_redownload, expected);
    }

    // An in-memory row is sufficient to check queue checkpoint ownership;
    // no actual recording, download, database, or file is used by this test.
    fn synthetic_verified_batch() -> batch::Batch {
        let row: batch::Item = serde_json::from_value(serde_json::json!({
            "key": "fixture-item",
            "title": "Synthetic item",
            "status": "Verified",
            "source": "fixture",
            "attempts": 1
        }))
        .unwrap();
        vec![row].into()
    }

    #[test]
    fn telegram_deferred_cancel_before_event_wins() {
        with_parked_workers(|q| {
            let id = q.add("https://example.invalid/fixture".into(), JobOpts::default(), None, None);
            let handle = CancelHandle::default();
            q.shared.lock().unwrap().current.push((id, 12, handle.clone()));
            q.handle(Event::AttemptStarted(id, 12));
            assert!(q.cancel(id));
            assert!(handle.is_cancelled());
            q.handle(Event::AttemptDeferred(id, 12, vec![], None));
            assert_eq!(q.job(id).unwrap().state, State::Cancelled);
            assert!(!q.deferred_until.contains_key(&id));
        });
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_system_cancel_hold_prevents_resume_but_user_cancel_wins() {
        use crate::telegram_dl::Hold;
        for resume_before_finish in [false, true] {
            for hold in [Hold::Unknown, Hold::NeedsReview, Hold::after(Some(60))] {
                with_parked_workers(|q| {
                    let id = q.add("https://www.deezer.com/track/123".into(), JobOpts::default(), None, None);
                    let handle = CancelHandle::default();
                    q.shared.lock().unwrap().current.push((id, 12, handle.clone()));
                    q.handle(Event::AttemptStarted(id, 12));
                    q.pause_system();
                    assert!(handle.is_cancelled());
                    if resume_before_finish { q.resume_system(); }
                    // Represents a hold observed after the actual Telegram
                    // operation returned cancellation, shared by worker forks.
                    handle.clone().remember_telegram_hold(hold);
                    q.handle(cancelled_attempt_event(id, 12, vec!["partial".into()], String::new(), &handle));
                    if !resume_before_finish { q.resume_system(); }
                    let job = q.job(id).unwrap();
                    assert_eq!(job.state, State::Paused);
                    assert_eq!(job.stage, "wait");
                    assert_eq!(job.files, ["partial"]);
                    assert!(q.wait_message(id).is_some());
                    assert_eq!(q.review_required(id), hold == Hold::NeedsReview);
                    assert!(!q.system_paused.contains_key(&id));
                    assert!(!q.lock().queue.iter().any(|(i,..)| *i == id));
                });
            }
        }
        with_parked_workers(|q| {
            let id = q.add("https://www.deezer.com/track/123".into(), JobOpts::default(), None, None);
            let handle = CancelHandle::default();
            q.shared.lock().unwrap().current.push((id, 12, handle.clone()));
            q.handle(Event::AttemptStarted(id, 12));
            q.pause_system();
            q.resume_system();
            handle.remember_telegram_hold(Hold::NeedsReview);
            q.cancel(id);
            q.handle(cancelled_attempt_event(id, 12, vec!["partial".into()], String::new(), &handle));
            assert_eq!(q.job(id).unwrap().state, State::Cancelled);
            assert!(!q.deferred_until.contains_key(&id));
            assert!(!q.lock().queue.iter().any(|(i,..)| *i == id));
        });
        with_parked_workers(|q| {
            // Unrelated attempt has no Telegram marker and resumes as before.
            let id = q.add("https://example.invalid/video".into(), JobOpts::default(), None, None);
            let handle = CancelHandle::default();
            q.shared.lock().unwrap().current.push((id, 12, handle.clone()));
            q.handle(Event::AttemptStarted(id, 12));
            q.pause_system();
            q.resume_system();
            q.handle(cancelled_attempt_event(id, 12, vec![], String::new(), &handle));
            assert_eq!(q.job(id).unwrap().state, State::Queued);
            assert!(!q.deferred_until.contains_key(&id));
        });
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_review_queue_restore_unknown_dominates() {
        use crate::telegram_dl::Hold;
        with_parked_workers(|q| {
            let id = q.add("fixture".into(), JobOpts { force_redownload: true, ..Default::default() }, None, None);
            q.handle(Event::AttemptStarted(id, 12));
            q.handle(Event::AttemptReviewRequired(id, 12, vec!["partial".into()]));
            assert!(q.review_required(id));
            assert_eq!(q.wait_message(id), Some(DlError::ReviewRequired.to_string()));
            q.resume(id);
            q.retry(id);
            q.resume_system();
            assert_eq!(q.job(id).unwrap().state, State::Paused);
            assert_eq!(q.job(id).unwrap().files, ["partial"]);
            q.restore_deferred(id, Hold::after(Some(20)));
            assert!(q.review_required(id));
            q.restore_deferred(id, Hold::Unknown);
            q.restore_deferred(id, Hold::NeedsReview);
            assert!(!q.review_required(id));
            assert_eq!(q.wait_message(id), Some(DlError::Deferred {retry_after:None}.to_string()));
            q.cancel(id);
            q.retry(id);
            assert_eq!(q.job(id).unwrap().state, State::Cancelled);
        });
    }

    #[test]
    fn telegram_deferred_queue_stays_paused_and_preserves_partial_files() {
        with_parked_workers(|q| {
            let id = q.add("https://example.invalid/fixture".into(), JobOpts::default(), None, None);
            q.handle(Event::AttemptStarted(id, 12));
            q.system_paused.insert(id, true);
            q.handle(Event::AttemptDeferred(id, 11, vec!["stale".into()], Some(12)));
            assert_eq!(q.job(id).unwrap().state, State::Running);
            q.handle(Event::AttemptDeferred(id, 12, vec!["fixture".into()], Some(60)));
            let job = q.job(id).unwrap();
            assert_eq!(job.state, State::Paused);
            assert_eq!(job.stage, "wait");
            assert_eq!(job.message, DlError::Deferred { retry_after: Some(60) }.to_string());
            assert!(job.error.is_empty());
            assert_eq!(job.files, ["fixture"]);
            assert!(!q.system_paused.contains_key(&id));
            q.resume(id);
            assert_eq!(q.job(id).unwrap().state, State::Paused);
            assert_eq!(q.ticket_state(&[id]), TicketState::Queued);
            assert!(q.wait_message(id).is_some());
            q.deferred_until.insert(id, (Some(std::time::Instant::now()), Some(0), false));
            assert!(q.wait_message(id).is_none());
            q.deferred_until.insert(id, (None, None, false));
            q.resume(id);
            assert_eq!(q.job(id).unwrap().state, State::Paused);
            assert!(q.wait_message(id).is_some());
            assert!(!q.cancel(id));
            assert_eq!(q.job(id).unwrap().state, State::Cancelled);
        });
    }

    #[test]
    fn music_force_retry_before_journal_disarms_force_and_requeues_ordinary() {
        with_parked_workers(|q| {
            let forced = JobOpts {
                force_redownload: true,
                ..Default::default()
            };
            for (url, failure) in [
                ("https://open.spotify.com/playlist/fixture", State::Error),
                ("https://open.spotify.com/album/fixture", State::Cancelled),
            ] {
                assert!(crate::music::is_music_url(url));
                let id = q.add(url.into(), forced.clone(), None, Some("fixture".into()));
                assert_queued_force(q, id, true);
                if failure == State::Cancelled {
                    q.cancel(id);
                } else {
                    q.handle(Event::AttemptStarted(id, 1));
                    q.handle(Event::AttemptFinish(
                        id,
                        1,
                        State::Error,
                        vec![],
                        Some("failed before fixture journal".into()),
                    ));
                }
                let failed = q.job(id).unwrap();
                assert_eq!(failed.state, failure);
                assert!(failed.batch.totals().is_none());
                assert!(failed.opts.force_redownload);
                q.retry(id);
                assert_queued_force(q, id, false);
                assert!(q.job(id).unwrap().batch.totals().is_none());
            }

            // Preserve the established retry contract: an initialized batch
            // gets a fresh view and ordinary disk/history checks on retry.
            let id = q.add(
                "https://open.spotify.com/playlist/fixture-batch".into(),
                forced,
                None,
                Some("fixture".into()),
            );
            let old = synthetic_verified_batch();
            q.jobs.iter_mut().find(|j| j.id == id).unwrap().batch = old.clone();
            q.cancel(id);
            q.retry(id);
            assert_queued_force(q, id, false);
            assert!(q.job(id).unwrap().batch.totals().is_none());
            assert_eq!(old.totals().unwrap().successful, 1);
        });
    }

    #[test]
    fn music_force_resume_disarms_force_without_losing_batch_progress() {
        with_parked_workers(|q| {
            let forced = JobOpts {
                force_redownload: true,
                ..Default::default()
            };
            let empty = q.add(
                "https://open.spotify.com/playlist/fixture-paused".into(),
                forced.clone(),
                None,
                Some("fixture".into()),
            );
            q.pause(empty);
            assert_eq!(q.job(empty).unwrap().state, State::Paused);
            assert!(q.job(empty).unwrap().batch.totals().is_none());
            q.resume(empty);
            assert_queued_force(q, empty, false);

            let id = q.add(
                "https://open.spotify.com/album/fixture-paused".into(),
                forced,
                None,
                Some("fixture".into()),
            );
            let previous = synthetic_verified_batch();
            q.jobs.iter_mut().find(|j| j.id == id).unwrap().batch = previous.clone();
            q.pause(id);
            assert_eq!(q.job(id).unwrap().state, State::Paused);
            q.resume(id);
            assert_queued_force(q, id, false);
            let resumed = q.job(id).unwrap();
            assert_eq!(resumed.batch.totals(), previous.totals());
            assert_eq!(resumed.batch.rows()[0].status, batch::Status::Verified);
            let shared = q.lock();
            let (_, _, _, _, queued_batch) =
                shared.queue.iter().find(|(i, ..)| *i == id).unwrap();
            assert_eq!(queued_batch.totals(), previous.totals());
        });
    }

    #[test]
    fn force_video_retry_resume_unchanged_and_explicit_new_music_force_allowed() {
        with_parked_workers(|q| {
            let forced = JobOpts {
                force_redownload: true,
                ..Default::default()
            };
            let url = "https://fixture.invalid/video.mp4";
            assert!(!crate::music::is_music_url(url));
            let video = q.add(url.into(), forced.clone(), None, Some("fixture".into()));
            q.cancel(video);
            q.retry(video);
            assert_queued_force(q, video, true);
            q.pause(video);
            q.resume(video);
            assert_queued_force(q, video, true);

            // The change applies at the restart boundary, not at explicit add.
            let first = q.add(
                "https://open.spotify.com/playlist/fixture".into(),
                forced.clone(),
                None,
                Some("fixture".into()),
            );
            q.cancel(first);
            q.retry(first);
            assert_queued_force(q, first, false);
            let explicit = q.add(
                "https://open.spotify.com/playlist/fixture".into(),
                forced,
                None,
                Some("fixture".into()),
            );
            assert_queued_force(q, explicit, true);
        });
    }


    #[test]
    fn order_pause_resume_move() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        let b = q.add(
            "https://b".into(),
            JobOpts::default(),
            None,
            Some("Бэ".into()),
        );
        let c = q.add("https://c".into(), JobOpts::default(), None, None);
        assert_eq!(q.job(b).unwrap().title, "Бэ");
        assert_eq!(q.job(a).unwrap().title, "https://a");
        assert_eq!(queued_urls(&q), ["https://a", "https://b", "https://c"]);
        q.move_job(c, -1);
        assert_eq!(queued_urls(&q), ["https://a", "https://c", "https://b"]);
        q.pause(a);
        assert_eq!(q.job(a).unwrap().state, State::Paused);
        assert_eq!(queued_urls(&q), ["https://c", "https://b"]);
        q.cancel(b);
        assert_eq!(q.job(b).unwrap().state, State::Cancelled);
        assert_eq!(queued_urls(&q), ["https://c"]);
        q.clear_done();
        assert!(q.job(b).is_none());
        q.move_job(a, 5); // за край — ничего
        assert_eq!(q.jobs.len(), 2);
    }

    #[test]
    fn finish_after_pause_is_paused_not_cancelled() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::Progress(
            a,
            Progress {
                stage: "video".into(),
                percent: 40.0,
                title: "Видео".into(),
                ..Default::default()
            },
        ));
        assert_eq!(q.job(a).unwrap().state, State::Running);
        assert_eq!(q.job(a).unwrap().title, "Видео");
        q.handle(Event::Progress(
            a,
            Progress {
                title: "https://youtu.be/x".into(),
                ..Default::default()
            },
        ));
        assert_eq!(
            q.job(a).unwrap().title,
            "Видео",
            "ссылка не затирает название"
        );
        q.pause(a);
        assert_eq!(
            q.handle(Event::Finish(a, State::Cancelled, vec![], None)),
            Outcome::Finished(a)
        );
        assert_eq!(q.job(a).unwrap().state, State::Paused);
        assert_eq!(q.job(a).unwrap().stage, "paused");
        // а обычная отмена — «отменено»
        let b = q.add("https://b".into(), JobOpts::default(), None, None);
        q.handle(Event::Progress(b, Progress::default()));
        q.handle(Event::Finish(b, State::Cancelled, vec![], None));
        assert_eq!(q.job(b).unwrap().state, State::Cancelled);
    }

    #[test]
    fn finish_message_and_tickets() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        let b = q.add("https://b".into(), JobOpts::default(), None, None);
        assert_eq!(q.ticket_state(&[a, b]), TicketState::Queued);
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::Progress(
            a,
            Progress {
                percent: 55.0,
                ..Default::default()
            },
        ));
        assert_eq!(q.ticket_state(&[a, b]), TicketState::Running(55.0));
        q.handle(Event::Finish(a, State::Done, vec!["x.mkv".into()], None));
        assert_eq!(
            q.job(a).unwrap().message,
            tr_format!("файлов: {}", "files: {}", 1)
        );
        assert_eq!(q.job(a).unwrap().percent, 100.0);
        q.handle(Event::Finish(
            b,
            State::Error,
            vec![],
            Some("HTTP 403\nподробности".into()),
        ));
        assert_eq!(q.job(b).unwrap().error, "HTTP 403");
        assert_eq!(
            q.ticket_state(&[a, b]),
            TicketState::Done(tr("файлов: 1", "files: 1").into())
        );
        assert_eq!(q.ticket_state(&[b]), TicketState::Error("HTTP 403".into()));
        q.retry(b);
        q.stop_all();
        assert_eq!(q.job(b).unwrap().state, State::Queued);
        assert!(queued_urls(&q).is_empty(), "stop_all чистит очередь нитей");
    }

    /// Каскад попыток: приходит с прогрессом, у плейлиста не смешивается между треками,
    /// «повторить» начинает цепочку заново.
    #[test]
    fn cascade_propagates_and_retry_clears() {
        let mut q = quiet();
        let a = q.add(
            "vgdlist:x.json".into(),
            JobOpts::default(),
            None,
            Some("Плейлист".into()),
        );
        let chain = |k: &str, st: &str, rs: &str| CascadeAttempt {
            source: k.into(),
            status: st.into(),
            reason: rs.into(),
        };
        // трек 1: не нашёлся
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::Progress(
            a,
            Progress {
                cascade: vec![
                    chain("soulseek", "failed", "не нашёлся"),
                    chain("trackers", "failed", "ничего похожего не нашлось"),
                ],
                ..Default::default()
            },
        ));
        assert_eq!(q.job(a).unwrap().cascade.len(), 2);
        // трек 2: другой каскад — карточка показывает его, а не смесь
        q.handle(Event::Progress(
            a,
            Progress {
                cascade: vec![chain("ytmusic", "ok", "взял с YouTube Music")],
                ..Default::default()
            },
        ));
        let j = q.job(a).unwrap();
        assert_eq!(j.cascade.len(), 1);
        assert_eq!(j.cascade[0].source, "ytmusic");
        // финальное «готово» (пустой каскад) последнюю цепочку не затирает
        q.handle(Event::Progress(a, Progress::default()));
        assert_eq!(q.job(a).unwrap().cascade.len(), 1);
        q.handle(Event::Finish(
            a,
            State::Error,
            vec![],
            Some("ничего похожего не нашлось".into()),
        ));
        q.retry(a);
        assert!(
            q.job(a).unwrap().cascade.is_empty(),
            "у повторной загрузки каскад начинается заново"
        );
    }

    /// Взятая нитью ссылка не ставится в очередь второй раз, пока карточка ещё «в очереди».
    #[test]
    fn taken_job_is_not_queued_twice() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        // нить взяла «a» (как в `work`), первое событие прогресса ещё не дошло
        {
            let mut sh = q.shared.lock().unwrap();
            sh.queue.pop_front();
            sh.taken.insert(a);
        }
        q.add("https://b".into(), JobOpts::default(), None, None); // sync
        assert_eq!(queued_urls(&q), ["https://b"]);
        q.shared.lock().unwrap().taken.remove(&a);
    }

    /// Приоритет: ↑ у ждущей карточки обгоняет ближайшую ждущую, мимо идущей и готовой.
    #[test]
    fn move_skips_running_and_done() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        let b = q.add("https://b".into(), JobOpts::default(), None, None);
        let c = q.add("https://c".into(), JobOpts::default(), None, None);
        let d = q.add("https://d".into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::AttemptStarted(b, 2));
        q.handle(Event::Progress(a, Progress::default())); // a качается
        q.handle(Event::Progress(b, Progress::default()));
        q.handle(Event::Finish(b, State::Done, vec![], None)); // b готова
        q.sync(); // в жизни a и b уже взяли нити
        assert_eq!(queued_urls(&q), ["https://c", "https://d"]);
        q.move_job(d, -1);
        assert_eq!(queued_urls(&q), ["https://d", "https://c"]);
        q.move_job(d, -1); // выше ждущих нет — на месте
        assert_eq!(queued_urls(&q), ["https://d", "https://c"]);
        q.move_job(a, 1); // идущую не двигаем
        assert_eq!(q.jobs[0].id, a);
        // перетаскивание
        q.reorder(&[c, a, d, 999]);
        assert_eq!(
            q.jobs.iter().map(|j| j.id).collect::<Vec<_>>(),
            [c, a, d, b]
        );
        assert_eq!(queued_urls(&q), ["https://c", "https://d"]);
    }

    #[test]
    fn pause_all_pauses_queued() {
        let mut q = quiet();
        let a = q.add("https://a".into(), JobOpts::default(), None, None);
        let b = q.add("https://b".into(), JobOpts::default(), None, None);
        q.pause_all();
        assert!([a, b]
            .iter()
            .all(|id| q.job(*id).unwrap().state == State::Paused));
        assert!(queued_urls(&q).is_empty());
    }

    #[test]
    fn system_pause_resumes_only_system_paused_jobs() {
        let mut q = quiet();
        let system = q.add("https://system".into(), JobOpts::default(), None, None);
        let user = q.add("https://user".into(), JobOpts::default(), None, None);
        q.pause(user);
        q.pause_system();
        assert_eq!(q.job(system).unwrap().state, State::Paused);
        assert_eq!(q.job(user).unwrap().state, State::Paused);
        q.resume_system();
        assert_eq!(q.job(system).unwrap().state, State::Queued);
        assert_eq!(q.job(user).unwrap().state, State::Paused);
    }

    #[test]
    fn explicit_action_invalidates_system_pause_marker() {
        let mut q = quiet();
        let id = q.add("https://one".into(), JobOpts::default(), None, None);
        q.pause_system();
        q.pause(id);
        q.resume_system();
        assert_eq!(q.job(id).unwrap().state, State::Paused);
    }

    #[test]
    fn runner_drop_releases_queue_without_channel_cycle() {
        for _ in 0..8 {
            let mut runner = Runner::new(Settings::default(), Arc::new(|_, _| {}));
            let weak = Arc::downgrade(&runner.queue);
            runner.shutdown();
            runner.shutdown();
            assert!(runner.pump.is_none());
            drop(runner);
            assert!(weak.upgrade().is_none(), "pump must not keep Queue alive");
        }
    }

    #[test]
    fn idle_handoff_claims_new_job_once_before_old_thread_exits() {
        let (events, rx) = channel();
        let gate = Arc::new(std::sync::Barrier::new(2));
        let worker_gate = gate.clone();
        let mut q = Queue::new(
            Settings::default(),
            Arc::new(move |ev| {
                let started = matches!(ev, Event::AttemptStarted(..));
                events.send(ev).unwrap();
                if started {
                    worker_gate.wait();
                }
            }),
        );
        let (release, old) = channel();
        q.worker = Some(std::thread::spawn(move || old.recv().unwrap()));
        q.worker_cycle = 1;
        let id = q.add(
            "https://example.invalid".into(),
            JobOpts::default(),
            None,
            None,
        );
        q.start();
        q.handle(Event::IdleWorker(false, 1));
        let recv = || rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
        let event = recv();
        assert!(matches!(event, Event::AttemptStarted(i, _) if i == id));
        q.handle(event);
        q.handle(Event::IdleWorker(false, 1));
        assert_eq!(q.worker_cycle, 2);
        assert!(q.cancel(id));
        gate.wait();
        release.send(()).unwrap();
        q.handle(recv());
        assert_eq!(q.job(id).unwrap().state, State::Cancelled);
        assert!(matches!(recv(), Event::IdleWorker(false, 2)));
        q.worker.take().unwrap().join().unwrap();
    }

    #[test]
    fn stale_attempt_progress_and_finish_are_ignored() {
        let mut q = quiet();
        let id = q.add("https://one".into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(id, 12));
        q.handle(Event::AttemptProgress(
            id,
            12,
            Progress {
                percent: 45.0,
                ..Default::default()
            },
        ));
        q.handle(Event::AttemptStarted(id, 13));
        q.handle(Event::AttemptProgress(
            id,
            12,
            Progress {
                percent: 99.0,
                ..Default::default()
            },
        ));
        q.handle(Event::AttemptFinish(
            id,
            12,
            State::Done,
            vec!["stale".into()],
            None,
        ));
        assert_eq!(q.job(id).unwrap().percent, 45.0);
        assert_eq!(q.job(id).unwrap().state, State::Running);
        assert!(q.job(id).unwrap().files.is_empty());
        q.handle(Event::AttemptFinish(
            id,
            13,
            State::Done,
            vec!["current".into()],
            None,
        ));
        assert_eq!(q.job(id).unwrap().files, ["current"]);
    }

    #[test]
    fn pause_cancels_claimed_job_before_first_progress() {
        let mut q = quiet();
        let id = q.add("https://one".into(), JobOpts::default(), None, None);
        let cancel = CancelHandle::default();
        q.shared
            .lock()
            .unwrap()
            .current
            .push((id, 1, cancel.clone()));
        q.pause(id);
        assert!(q.pausing.contains(&id));
        assert!(cancel.is_cancelled());
        q.handle(Event::AttemptStarted(id, 1));
        q.handle(Event::AttemptFinish(id, 1, State::Cancelled, vec![], None));
        assert_eq!(q.job(id).unwrap().state, State::Paused);

        let other = q.add("https://example.invalid".into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(other, 2));
        q.pause(other);
        q.handle(Event::AttemptFinish(other, 2, State::Error, vec![], Some("tool error".into())));
        assert_eq!(q.job(other).unwrap().state, State::Paused);
        assert_eq!(q.job(other).unwrap().error, "tool error");
    }

    #[test]
    fn pause_keeps_cache_owner() {
        let mut q = quiet();
        let url = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789";
        let a = q.add(url.into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::Progress(a, Progress::default()));
        q.pause(a);
        q.handle(Event::Finish(a, State::Cancelled, vec![], None));
        assert_eq!(q.job(a).unwrap().state, State::Paused);
        assert!(q.cleanup_pending.is_empty());
        assert_eq!(q.cache_to_cleanup(a + 1, url), None);
    }

    #[test]
    fn remove_running_defers_cleanup_until_finish() {
        let mut q = quiet();
        let url = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789";
        let a = q.add(url.into(), JobOpts::default(), None, None);
        q.handle(Event::AttemptStarted(a, 1));
        q.handle(Event::Progress(a, Progress::default()));
        q.remove(a);
        assert!(q.job(a).is_none());
        assert_eq!(q.cleanup_pending.get(&a).map(String::as_str), Some(url));
        q.handle(Event::Finish(a, State::Cancelled, vec![], None));
        assert!(!q.cleanup_pending.contains_key(&a));
    }

    #[test]
    fn duplicate_active_url_retains_shared_cache() {
        let mut q = quiet();
        let url = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789";
        let a = q.add(url.into(), JobOpts::default(), None, None);
        let b = q.add(url.into(), JobOpts::default(), None, None);
        q.handle(Event::Progress(a, Progress::default()));
        q.handle(Event::Finish(a, State::Done, vec![], None));
        assert_eq!(q.cache_to_cleanup(a, url), None);
        q.handle(Event::Finish(b, State::Done, vec![], None));
        assert_eq!(q.cache_to_cleanup(b, url), Some(url.to_string()));
    }
}
