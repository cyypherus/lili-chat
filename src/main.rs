use std::{collections::BTreeMap, str::FromStr};

use iroh::{KeyParsingError, NodeId};
use ui::*;

use crate::{
    audio_config::UiAudioConfig,
    worker::{CallState, Event, Worker, WorkerHandle},
};

mod audio_config;
mod worker;

const C_1: Color = Color::from_rgb8(30, 28, 78);

struct State {
    remote_node_id: Option<Result<NodeId, KeyParsingError>>,
    worker: WorkerHandle,
    our_node_id: Option<NodeId>,
    devices: callme::audio::Devices,
    audio_config: UiAudioConfig,
    calls: BTreeMap<NodeId, CallState>,
    paste_button: ButtonState,
}

impl State {
    fn handle_worker_events(&mut self) {
        while let Ok(event) = self.worker.event_rx.try_recv() {
            match event {
                Event::EndpointBound(node_id) => {
                    self.our_node_id = Some(node_id);
                }
                Event::SetCallState(node_id, call_state) => {
                    if matches!(call_state, CallState::Aborted) {
                        self.calls.remove(&node_id);
                    } else {
                        self.calls.insert(node_id, call_state);
                    }
                }
            }
        }
    }
    fn paste_node_id(&mut self) {
        let pasted = {
            arboard::Clipboard::new()
                .expect("failed to access clipboard")
                .get_text()
                .expect("failed to get text from clipboard")
        };

        let node_id = NodeId::from_str(&pasted);
        self.remote_node_id = Some(node_id);
    }
}

fn main() {
    let handle = Worker::spawn();
    let devices =
        callme::audio::AudioContext::list_devices_sync().expect("failed to list audio devices");
    let state = State {
        remote_node_id: Default::default(),
        worker: handle,
        our_node_id: None,
        devices,
        audio_config: Default::default(),
        calls: Default::default(),
        paste_button: ButtonState::default(),
    };

    AppBuilder::new(state, || {
        dynamic(|s: &mut State, _: &mut AppState<State>| {
            stack(vec![
                rect(id!()).fill(Color::BLACK).finish(),
                space(),
                button(id!(), binding!(State, paste_button))
                    .corner_rounding(10.)
                    .fill(C_1)
                    .label(move |button| {
                        svg(id!(), include_str!("assets/paste.svg"))
                            .fill(Color::WHITE)
                            .finish()
                            .pad(10.)
                    })
                    .on_click(|s, _app| {
                        s.paste_node_id();
                    })
                    .finish()
                    .height(40.)
                    .width(40.),
                // if s.calls.is_empty() { space() } else { space() },
            ])
        })
    })
    .on_frame(|s: &mut State, _: &mut AppState<State>| {
        s.handle_worker_events();
    })
    .start();
}
