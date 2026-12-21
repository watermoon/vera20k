//! Consume mission UI input before the tactical map can order or select units.
use super::{AppState, ElementState, GameScreen, KeyCode, MouseButton, PhysicalKey, WindowEvent};
use crate::app::presentation::{
    mission_layout,
    mission_navigation::{self as nav, Action, Book},
};

pub(super) fn consume(state: &mut AppState, event: &WindowEvent) -> bool {
    let screen = state.frontend.chrome.screen();
    let m = &mut state.match_state;
    if *screen != GameScreen::InGame || m.menus.is_open() {
        return false;
    }
    let Some(p) = m.match_presentation.effects().mission_progress else {
        return false;
    };
    if !p.nav.enabled || p.waiting {
        return false;
    }
    let left = matches!(
        event,
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Pressed,
            ..
        }
    );
    let release = matches!(
        event,
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Released,
            ..
        }
    );
    let cancel = matches!(event,WindowEvent::Focused(false)|WindowEvent::Resized(_));
    let escape = matches!(event,WindowEvent::KeyboardInput{event:key,is_synthetic:false,..}
        if key.state.is_pressed() && !key.repeat && key.physical_key==PhysicalKey::Code(KeyCode::Escape));
    if cancel || p.nav.details || p.nav.visit.is_some() || p.triggered.is_some() {
        if let Some(progress)=m.match_presentation.effects_mut().mission_progress.as_mut(){
            progress.nav.garrison.drag=None;
            if cancel {progress.nav.capture_release=false;}
        }
    } else if m.live_network.is_none() && (left || release || escape || p.nav.garrison.drag.is_some()
        || matches!(event,WindowEvent::MouseInput{..}|WindowEvent::MouseWheel{..})) {
        use crate::app::presentation::mission_objectives::garrison;
        let (x,y,w,h)=crate::app::input::camera::tactical_viewport_px(
            &state.platform,&state.renderer,screen,m.match_presentation.sidebar_layout_spec(),&state.settings);
        let view=[x as i32,y as i32,w as i32,h as i32];
        if let Some((info,mut editor,b))=garrison::selected(&m.sim_runtime,p.nav.garrison,view,
            [m.input.camera_x(),m.input.camera_y()],m.input.zoom_level(),p.support.is_some()){
            if editor.drag.is_some() && let WindowEvent::CursorMoved{position,..}=event {
                crate::app::state::set_cursor_from_window(&state.platform,&state.renderer,screen,
                    &mut m.input,position.x as f32,position.y as f32);
            }
            let (cx,cy)=m.input.cursor_position();
            let point=(cx as i32,cy as i32);
            let over=nav::inside(b.bounds,point);
            let mut consumed=true;
            let mut order=None;
            if escape {consumed=editor.cancel();}
            else if release && editor.drag.is_some(){order=editor.release();}
            else if editor.drag.is_some() && matches!(event,WindowEvent::CursorMoved{..}){
                editor.slide(b,point.0,info.maximum);
            }
            else if over && left {order=editor.press(b,point,info.limit,info.maximum);}
            else if over && let WindowEvent::MouseWheel{delta,..}=event{
                let d=match delta{
                    super::MouseScrollDelta::LineDelta(_,y)=>*y,
                    super::MouseScrollDelta::PixelDelta(p)=>p.y as f32/30.,
                };
                editor.wheel(d.round() as i32);
            }
            else {consumed=over && matches!(event,WindowEvent::MouseInput{state:ElementState::Pressed,..});}
            if consumed {
                if let Some(progress)=m.match_presentation.effects_mut().mission_progress.as_mut(){
                    progress.nav.garrison=editor;
                    if left || release {progress.nav.capture_release=left;}
                }
                if let Some(order)=order
                    && let Some(owner)=crate::app::input::commands::preferred_local_owner_name(&m.sim_runtime){
                    let _=crate::app::input::commands::try_schedule_command(&mut m.sim_runtime,
                        &m.match_diagnostics,None,&owner,
                        crate::sim::command::Command::Garrison{building:info.id,order});
                }
                state.platform.window.request_redraw();
                return true;
            }
        } else if p.nav.garrison.drag.is_some()
            && let Some(progress)=m.match_presentation.effects_mut().mission_progress.as_mut(){
            progress.nav.garrison.drag=None;
        }
    }
    if release && p.nav.capture_release {
        if let Some(p) = m.match_presentation.effects_mut().mission_progress.as_mut() {
            p.nav.capture_release = false;
        }
        return true;
    }
    if let Some(visit) = p.nav.visit {
        if let Some(kind) = visit.intel() {
            let space = matches!(event, WindowEvent::KeyboardInput { event: key, is_synthetic: false, .. }
                if key.state.is_pressed() && !key.repeat && key.physical_key == PhysicalKey::Code(KeyCode::Space));
            let (x, y) = m.input.cursor_position();
            let card = nav::Plate::new(kind, state.renderer.render_width(screen) as i32,
                state.renderer.render_height(screen) as i32);
            if (space || (left && nav::inside(card.button(), (x as i32, y as i32))))
                && let Some(progress) = m.match_presentation.effects_mut().mission_progress.as_mut()
                && let Some(visit) = progress.nav.visit.as_mut()
                && visit.confirm()
            {
                progress.nav.capture_release = left;
                log::info!("Mission intel confirmed kind={kind:?} tick={} ms={}",
                    m.sim_runtime.committed_tick(), crate::app::match_runtime::frame_pacer::wall_clock_ms());
                state.platform.window.request_redraw();
                return true;
            }
        }
        // The camera is temporarily showing another part of the map. Never
        // turn a click there into a command, a selection or another jump.
        match event {
            WindowEvent::Focused(false) | WindowEvent::Resized(_) => {
                if let Some(visit) = m.match_presentation.effects_mut().mission_progress.as_mut()
                    .and_then(|p| p.nav.visit.as_mut())
                {
                    visit.suspend();
                }
                return false;
            }
            WindowEvent::MouseInput { .. } => {
                if left && let Some(p) = m.match_presentation.effects_mut().mission_progress.as_mut() {
                    p.nav.capture_release = true;
                }
                return true;
            }
            WindowEvent::KeyboardInput { .. } | WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. } | WindowEvent::PanGesture { .. }
            | WindowEvent::Touch(_) => return true,
            _ => {}
        }
    }
    let manual = matches!(
        event,
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            ..
        } | WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. }
            | WindowEvent::PanGesture { .. }
            | WindowEvent::Touch(_)
    ) || matches!(event, WindowEvent::KeyboardInput { event: key, is_synthetic: false, .. }
        if key.state.is_pressed() && !key.repeat);
    if manual || matches!(event, WindowEvent::Focused(false) | WindowEvent::Resized(_)) {
        if let Some(p) = m.match_presentation.effects_mut().mission_progress.as_mut() {
            if let Some(scene) = p.nav.opening.as_mut().filter(|s| !s.finished()) {
                if manual {
                    scene.skip();
                    log::info!("Mission opening skipped by player");
                    state.platform.window.request_redraw();
                    if matches!(event, WindowEvent::KeyboardInput { event: key, .. }
                        if matches!(key.physical_key, PhysicalKey::Code(
                            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)))
                    {
                        return true;
                    }
                } else {
                    scene.suspend();
                }
            }
        }
    }
    if let WindowEvent::CursorMoved { position, .. } = event
        && (p.nav.details || p.nav.visit.is_some())
    {
        crate::app::state::set_cursor_from_window(
            &state.platform,
            &state.renderer,
            screen,
            &mut m.input,
            position.x as f32,
            position.y as f32,
        );
        state.platform.window.request_redraw();
        return true;
    }
    let esc = matches!(event,WindowEvent::KeyboardInput{event:key,is_synthetic:false,..}
        if key.state.is_pressed() && !key.repeat && key.physical_key==PhysicalKey::Code(KeyCode::Escape));
    let (x, y) = m.input.cursor_position();
    let point = (x as i32, y as i32);
    let north = p.support.is_some();
    let action = if p.nav.details {
        if esc {
            Some(Action::Close)
        } else if left {
            Book::new(
                state.renderer.render_width(screen) as i32,
                state.renderer.render_height(screen) as i32,
            )
            .hit(point, north)
        } else {
            None
        }
    } else if left
        || matches!(
            event,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            }
        )
    {
        let (x, y, w, h) = crate::app::input::camera::tactical_viewport_px(
            &state.platform,
            &state.renderer,
            screen,
            m.match_presentation.sidebar_layout_spec(),
            &state.settings,
        );
        let panel = mission_layout::tracker_bounds([x as i32, y as i32, w as i32, h as i32], north);
        if !nav::inside(panel, point) {
            return false;
        }
        if !left {
            return true;
        }
        nav::tracker_hit(panel, north, p.ready_target().is_some(), point)
    } else {
        return false;
    };
    if left && let Some(progress) = m.match_presentation.effects_mut().mission_progress.as_mut() {
        progress.nav.capture_release = true;
    }
    if let Some(action) = action {
        if let Some(progress) = m.match_presentation.effects_mut().mission_progress.as_mut() {
            progress.nav.details = action == Action::Details;
        }
        log::info!(
            "Mission journal {action:?} tick={}",
            m.sim_runtime.committed_tick()
        );
        if action == Action::Ready
            && let Some(after_warning) = p.ready_target()
            && m.live_network.is_none()
            && let Some(owner) =
                crate::app::input::commands::preferred_local_owner_name(&m.sim_runtime)
        {
            let submitted = crate::app::input::commands::try_schedule_command(
                &mut m.sim_runtime,
                &m.match_diagnostics,
                None,
                &owner,
                crate::sim::command::Command::FinishDeployment { after_warning },
            );
            log::info!("Mission deployment after_warning={after_warning} queued={submitted:?}");
        }
        if let Action::Locate(i) = action
            && p.triggered.is_none()
            && let Some(site) = p.nav.sites[i]
        {
            let (input, world) = m.camera_mut();
            crate::app::input::camera::apply_trigger_camera(
                &state.platform,
                &state.renderer,
                screen,
                input,
                world,
                &state.settings,
                site.coord,
                None,
            );
        }
        state.platform.window.request_redraw();
        return true;
    }
    left || (p.nav.details
        && matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::PinchGesture { .. }
                | WindowEvent::Touch(_)
        ))
}
