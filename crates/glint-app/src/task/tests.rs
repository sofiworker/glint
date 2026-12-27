use super::*;
use std::sync::mpsc::{self, Receiver, Sender};

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn single_rejects_replacement_until_the_outcome_is_acknowledged() {
    let mut tasks = Tasks::default();
    let mut single = Single::default();
    let (wake, events) = events();
    let (release, hold) = mpsc::channel();
    single
        .start(&mut tasks, wake.clone(), move || {
            hold.recv_timeout(TIMEOUT).unwrap();
            Err(io::ErrorKind::AlreadyExists.into())
        })
        .unwrap();
    assert_eq!(
        single
            .start(&mut tasks, wake.clone(), || Ok(()))
            .unwrap_err()
            .kind(),
        io::ErrorKind::ResourceBusy
    );
    release.send(()).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(
        single
            .start(&mut tasks, wake.clone(), || Ok(()))
            .unwrap_err()
            .kind(),
        io::ErrorKind::ResourceBusy
    );
    assert_eq!(
        single.take_result().unwrap().unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    single.start(&mut tasks, wake, || Ok(())).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    single.take_result().unwrap().unwrap();
}

fn events() -> (Waker, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    (Waker::new(move || tx.send(()).unwrap()), rx)
}

struct Request {
    id: u32,
    started: Sender<u32>,
    hold: Option<Receiver<()>>,
}

fn run(request: Request, cancelled: &dyn Fn() -> bool) -> io::Result<u32> {
    request.started.send(request.id).unwrap();
    if let Some(hold) = request.hold {
        hold.recv_timeout(TIMEOUT).unwrap();
        if cancelled() {
            request.started.send(0).unwrap();
        }
    }
    Ok(request.id)
}

#[test]
fn burst_replaces_pending_work_without_waiting_for_a_ui_update() {
    let mut tasks = Tasks::default();
    let mut latest = Latest::new(run);
    let (wake, events) = events();
    let (started, ids) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    let request = |id, hold| Request {
        id,
        started: started.clone(),
        hold,
    };
    assert!(tasks.0.is_none());
    latest
        .request(&mut tasks, request(1, Some(hold)), wake.clone())
        .unwrap();
    assert_eq!(ids.recv_timeout(TIMEOUT).unwrap(), 1);
    for id in 2..=100 {
        latest
            .request(&mut tasks, request(id, None), wake.clone())
            .unwrap();
    }
    assert!(latest.take_result().is_none());
    release.send(()).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(ids.try_iter().collect::<Vec<_>>(), [0, 100]);
    assert_eq!(latest.take_result().unwrap().unwrap(), 100);
    assert!(latest.take_result().is_none());
    assert!(events.try_recv().is_err());
}

#[test]
fn closing_cancels_active_and_pending_work_and_reopening_accepts_new_work() {
    let mut tasks = Tasks::default();
    let mut latest = Latest::new(run);
    let (wake, events) = events();
    let (started, ids) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    let request = |id, hold| Request {
        id,
        started: started.clone(),
        hold,
    };
    latest
        .request(&mut tasks, request(1, Some(hold)), wake.clone())
        .unwrap();
    assert_eq!(ids.recv_timeout(TIMEOUT).unwrap(), 1);
    latest
        .request(&mut tasks, request(2, None), wake.clone())
        .unwrap();
    latest.cancel();
    latest.cancel();
    release.send(()).unwrap();
    assert_eq!(ids.recv_timeout(TIMEOUT).unwrap(), 0);
    assert!(latest.take_result().is_none());
    latest.request(&mut tasks, request(3, None), wake).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(ids.try_iter().collect::<Vec<_>>(), [3]);
    assert_eq!(latest.take_result().unwrap().unwrap(), 3);
}

#[test]
fn errors_wake_once_and_unread_results_do_not_survive_replacement() {
    let mut tasks = Tasks::default();
    let mut latest = Latest::new(|value: io::Result<u32>, _| value);
    let (wake, events) = events();
    latest
        .request(
            &mut tasks,
            Err(io::ErrorKind::InvalidData.into()),
            wake.clone(),
        )
        .unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(
        latest.take_result().unwrap().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    latest.request(&mut tasks, Ok(1), wake.clone()).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    latest.request(&mut tasks, Ok(2), wake).unwrap();
    events.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(latest.take_result().unwrap().unwrap(), 2);
    assert!(events.try_recv().is_err());
}

#[test]
fn shutdown_releases_the_inbox_without_waiting_on_the_ui() {
    let mut tasks = Tasks::default();
    let mut latest = Latest::new(run);
    let (wake, events) = events();
    let (started, ids) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    latest
        .request(
            &mut tasks,
            Request {
                id: 1,
                started: started.clone(),
                hold: Some(hold),
            },
            wake.clone(),
        )
        .unwrap();
    assert_eq!(ids.recv_timeout(TIMEOUT).unwrap(), 1);
    latest
        .request(
            &mut tasks,
            Request {
                id: 2,
                started,
                hold: None,
            },
            wake,
        )
        .unwrap();
    drop(latest);
    release.send(()).unwrap();
    drop(tasks);
    assert_eq!(ids.try_iter().collect::<Vec<_>>(), [0]);
    assert!(matches!(
        events.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}
