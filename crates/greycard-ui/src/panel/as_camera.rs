//! The Light section's As shot: the sliders brought to the JPEG the
//! camera embedded in the open raw, by a fit on a thread of its own
//! ([`greycard_engine::as_camera`]), as one step of the history.

use std::rc::Rc;

use greycard_edit::history::AS_CAMERA;
use greycard_edit::{Edit, Section};
use greycard_engine::as_camera::{self, AsCamera};
use slint::ComponentHandle;

use crate::panel::edit::{read_edit, record_panel};
use crate::worker::Worker;
use crate::{App, Shared, State, tr};

/// A fit under way: whose frame, and the edit it was asked for.
pub(crate) struct Run {
    pub(crate) key: crate::versions::Key,
    asked: Edit,
    /// Tells this run's answer from that of a run it took the place of.
    id: u64,
}

/// The button as the open frame has it: dimmed while its fit runs.
pub(crate) fn show(st: &State, app: &App) {
    let open = st.current.and_then(|c| st.key_of(c));
    let fitting = st
        .develop
        .as_camera
        .as_ref()
        .is_some_and(|run| open.as_ref() == Some(&run.key));
    if app.get_as_camera_fitting() != fitting {
        app.set_as_camera_fitting(fitting);
    }
}

/// The button pressed: the fit started, unless the frame's runs.
fn pressed(st: &mut State, app: &App) {
    let Some(c) = st.current else {
        return;
    };
    if let Some(why) = crate::rows::not_kept(st, c) {
        app.set_status(why.into());
        return;
    }
    if crate::panel::queue_view::refused(st, "as shot in camera")
        || st.culling.cull.is_some()
        || app.get_as_camera_fitting()
    {
        return;
    }
    if let Some(key) = st.key_of(c) {
        let edit = read_edit(app, &st.develop.edit, st.develop.target);
        start(st, app, key, edit);
    }
}

/// `edit` as the open frame's next state, and on the panel; what the
/// panel held recorded before it.
fn record(st: &mut State, app: &App, worker: &Worker, edit: Edit, label: Option<String>) {
    record_panel(st, app);
    if let Some(c) = st.current
        && let Some(mut line) = st.line_mut(c)
    {
        line.record_as(edit, label);
    }
    crate::panel::history::take_current(st, app, worker);
}

/// Fit the sliders for the frame `key` on a thread of its own.
fn start(st: &mut State, app: &App, key: crate::versions::Key, asked: Edit) {
    thread_local! {
        static RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let id = RUNS.with(|n| n.replace(n.get() + 1));
    let path = key.path.clone();
    st.develop.as_camera = Some(Run {
        key,
        asked: asked.clone(),
        id,
    });
    show(st, app);
    app.set_status(tr!("fitting the sliders to the camera's preview...").into());
    #[cfg(test)]
    if HELD.with(|h| h.get()) {
        return;
    }
    let app_weak = app.as_weak();
    std::thread::spawn(move || {
        let fitted = std::panic::catch_unwind(|| {
            let lenses = greycard_lens::Store::user()
                .ok()
                .and_then(|s| s.load())
                .map(|(db, _)| db);
            as_camera::fit(&path, &asked, lenses.as_ref())
        })
        .unwrap_or_else(|panic| Err(crate::worker::panic_message(&*panic)));
        let _ = slint::invoke_from_event_loop(move || {
            let (Some(app), Some(state), Some(worker)) = (
                app_weak.upgrade(),
                crate::STATE.with(|s| s.borrow().clone()),
                crate::WORKER.with(|w| w.borrow().clone()),
            ) else {
                return;
            };
            landed(&mut state.borrow_mut(), &app, &worker, id, fitted);
        });
    });
}

#[cfg(test)]
thread_local! {
    /// A test answers the fit itself, through [`landed`].
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The fit's answer, laid on the edit as the panel has it by now; let
/// go where its frame was left.
fn landed(st: &mut State, app: &App, worker: &Worker, id: u64, fitted: Result<AsCamera, String>) {
    let Some(run) = st.develop.as_camera.take_if(|run| run.id == id) else {
        return;
    };
    let open = st.current.and_then(|c| st.key_of(c));
    if open.as_ref() != Some(&run.key) {
        return;
    }
    let edit = read_edit(app, &st.develop.edit, st.develop.target);
    // The numbers are for the profile and the curve they were fitted
    // on, and in culling the panel takes no state.
    let moved = !FITTED_ON.iter().all(|s| s.same(&run.asked, &edit));
    match fitted {
        Ok(_) if moved || st.culling.cull.is_some() => {
            tracing::info!("as shot in camera: the frame's develop changed under the fit");
            app.set_status("".into());
        }
        Ok(fitted) => {
            crate::panel::original::off(st, app, false);
            let edit = as_camera::with_rendering(&fitted.edit, &edit);
            app.set_status("".into());
            record(st, app, worker, edit, Some(AS_CAMERA.to_string()));
        }
        Err(why) => {
            tracing::warn!("as shot in camera: {}: {why}", run.key.path.display());
            app.set_status(
                tr!("the sliders were not fitted to the camera's preview; see the log").into(),
            );
        }
    }
    show(st, app);
}

/// The sections a fit is made on, left as the edit has them.
const FITTED_ON: [Section; 2] = [Section::Camera, Section::DisplayCurve];

pub(crate) fn install(app: &App, state: &Rc<Shared>) {
    let (state, app_weak) = (state.clone(), app.as_weak());
    app.on_light_as_camera(move || {
        if let Some(app) = app_weak.upgrade() {
            pressed(&mut state.borrow_mut(), &app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait() {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(
            crate::panel::edit::SAVE_MS + 100,
        ));
    }

    /// A frame open on a window, its fits answered by the test.
    fn opened() -> (App, Rc<Shared>, Rc<Worker>) {
        HELD.with(|h| h.set(true));
        let app = crate::testing::window(2);
        let (state, worker) = crate::testing::state_for(&app, crate::testing::folder(2));
        app.invoke_select(0);
        wait();
        (app, state, worker)
    }

    /// The run waited on answered with an exposure and a saturation.
    fn answer(app: &App, state: &Rc<Shared>, worker: &Worker, id: u64) {
        let mut edit = Edit::default();
        edit.light.exposure = -0.5;
        edit.color.saturation = 0.25;
        let fitted = AsCamera {
            edit,
            before: 0.03,
            after: 0.01,
            monochrome: false,
        };
        landed(&mut state.borrow_mut(), app, worker, id, Ok(fitted));
        wait();
    }

    fn running(state: &Rc<Shared>) -> Option<u64> {
        state.borrow().develop.as_camera.as_ref().map(|r| r.id)
    }

    fn steps(state: &Rc<Shared>) -> usize {
        state.borrow().sidecars[0].history.len()
    }

    #[test]
    fn a_press_sets_the_sliders_as_one_step_and_undo_gives_them_back() {
        let (app, state, worker) = opened();
        app.set_exposure(1.0);
        app.invoke_view_changed();
        wait();
        let before = steps(&state);

        app.invoke_light_as_camera();
        assert!(app.get_as_camera_fitting(), "dimmed while it fits");
        assert_eq!(app.get_exposure(), 1.0);
        let run = running(&state).expect("a run");
        app.invoke_light_as_camera();
        assert_eq!(running(&state), Some(run), "a second press starts none");
        answer(&app, &state, &worker, run);
        assert!(!app.get_as_camera_fitting());
        assert_eq!((app.get_exposure(), app.get_saturation()), (-0.5, 0.25));
        assert_eq!(steps(&state), before + 1);
        assert_eq!(state.borrow().sidecars[0].current_label(), Some(AS_CAMERA));

        app.invoke_undo();
        wait();
        assert_eq!((app.get_exposure(), app.get_saturation()), (1.0, 0.0));
    }

    #[test]
    fn an_answer_for_a_frame_left_is_let_go() {
        let (app, state, worker) = opened();
        app.invoke_light_as_camera();
        let run = running(&state).expect("a run");
        app.invoke_select(1);
        wait();
        assert!(!app.get_as_camera_fitting(), "the other frame has no fit");
        answer(&app, &state, &worker, run);
        assert_eq!(app.get_exposure(), 0.0);
    }

    #[test]
    fn a_fit_that_failed_leaves_the_edit_and_says_so() {
        let (app, state, worker) = opened();
        let before = steps(&state);
        app.invoke_light_as_camera();
        let id = running(&state).expect("a run");
        landed(
            &mut state.borrow_mut(),
            &app,
            &worker,
            id,
            Err("the file carries no camera JPEG".into()),
        );
        wait();
        assert!(!app.get_as_camera_fitting());
        assert_eq!(steps(&state), before);
        assert!(app.get_status().contains("not fitted"));
    }
}
