use callme::audio::AudioConfig;
use cpal::traits::{DeviceTrait, HostTrait};
use iroh::{KeyParsingError, NodeId};
use log::info;
use std::{collections::BTreeMap, str::FromStr};
use ui::*;
use worker::Command;

use crate::{
    audio_config::UiAudioConfig,
    worker::{CallState, Event, Worker, WorkerHandle},
};

mod audio_config;
mod worker;

const C_0: Color = Color::from_rgb8(53, 41, 119);
const C_1: Color = Color::from_rgb8(30, 28, 78);
const C_2: Color = Color::from_rgb8(20, 19, 60);
const C_G: Color = Color::from_rgb8(3, 252, 177);

struct State {
    remote_node_id: Option<Result<NodeId, KeyParsingError>>,
    worker: WorkerHandle,
    our_node_id: Option<NodeId>,
    devices: callme::audio::Devices,
    audio_config: UiAudioConfig,
    default_devices_loaded: bool,
    calls: BTreeMap<NodeId, CallState>,
    paste_button: ButtonState,
    connect_button: ButtonState,
    room_state: RoomState,
    create_room_button: ButtonState,
    join_room_button: ButtonState,
    okay_button: ButtonState,
    cancel_button: ButtonState,
}

impl State {
    fn handle_worker_events(&mut self) {
        if !self.default_devices_loaded {
            self.default_devices_loaded = true;
            let host = cpal::default_host();
            if let Some(default_input) = host.default_input_device()
                && let Ok(default_input_name) = default_input.name()
            {
                self.audio_config.selected_input = default_input_name;
            }
            if let Some(default_output) = host.default_output_device()
                && let Ok(default_output_name) = default_output.name()
            {
                self.audio_config.selected_output = default_output_name;
            }
            self.cmd(Command::SetAudioConfig {
                audio_config: AudioConfig::from(&self.audio_config),
            });
        }
        for (node_id, state) in &self.calls {
            dbg!("calls", node_id, state);
            if matches!(state, CallState::Incoming) {
                self.cmd(Command::HandleIncoming {
                    node_id: *node_id,
                    accept: true,
                });
            }
        }
        while let Ok(event) = self.worker.event_rx.try_recv() {
            dbg!("Received event", &event);
            match event {
                Event::EndpointBound(node_id) => {
                    info!("Endpoint bound: {}", node_id);
                    self.our_node_id = Some(node_id);
                }
                Event::SetCallState(node_id, call_state) => {
                    if matches!(call_state, CallState::Aborted) {
                        self.calls.remove(&node_id);
                    } else {
                        self.calls.insert(node_id, call_state);
                        if matches!(call_state, CallState::Active)
                            && self.room_state != RoomState::ActiveRoom
                        {
                            self.room_state = RoomState::ActiveRoom;
                        }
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
    fn copy_node_id(&mut self) {
        let node_id = self.our_node_id.unwrap();
        let node_id_str = node_id.to_string();
        arboard::Clipboard::new()
            .expect("failed to access clipboard")
            .set_text(node_id_str)
            .expect("failed to set text to clipboard");
    }
    fn cmd(&self, command: Command) {
        dbg!("Sending command", &command);
        self.worker
            .command_tx
            .send_blocking(command)
            .expect("worker thread is dead");
    }
    fn connect(&mut self) {
        dbg!("Connecting to remote node");
        if let Some(Ok(remote)) = self.remote_node_id {
            dbg!("Remote node ID: {}", remote);
            self.cmd(Command::Call { node_id: remote });
        }
    }
    fn abort_all(&mut self) {
        for node_id in self.calls.keys() {
            self.cmd(Command::Abort { node_id: *node_id });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoomState {
    Create,
    Join,
    Select,
    ActiveRoom,
}

fn main() {
    env_logger::init();
    let handle = Worker::spawn();
    let devices =
        callme::audio::AudioContext::list_devices_sync().expect("failed to list audio devices");
    let state = State {
        remote_node_id: Default::default(),
        worker: handle,
        our_node_id: None,
        devices,
        audio_config: Default::default(),
        default_devices_loaded: false,
        calls: Default::default(),
        paste_button: ButtonState::default(),
        connect_button: ButtonState::default(),
        room_state: RoomState::Select,
        create_room_button: ButtonState::default(),
        join_room_button: ButtonState::default(),
        okay_button: ButtonState::default(),
        cancel_button: ButtonState::default(),
    };

    AppBuilder::new(state, || {
        dynamic(|s: &mut State, _: &mut AppState<State>| {
            stack(vec![
                rect(id!()).fill(Color::BLACK).finish(),
                space(),
                match s.room_state {
                    RoomState::Create => create_room_view(),
                    RoomState::Join => join_room_view(),
                    RoomState::ActiveRoom => active_room_view(),
                    RoomState::Select => row_spaced(
                        10.,
                        vec![
                            button(id!(), binding!(State, create_room_button))
                                .corner_rounding(10.)
                                .fill(C_1)
                                .text_label("Create")
                                .on_click(|s, _app| {
                                    s.room_state = RoomState::Create;
                                })
                                .finish()
                                .height(40.)
                                .width(80.),
                            button(id!(), binding!(State, join_room_button))
                                .corner_rounding(10.)
                                .fill(C_1)
                                .text_label("Join")
                                .on_click(|s, _app| {
                                    s.room_state = RoomState::Join;
                                })
                                .finish()
                                .height(40.)
                                .width(80.),
                        ],
                    ),
                },
            ])
        })
    })
    .on_frame(|s: &mut State, _: &mut AppState<State>| {
        s.handle_worker_events();
    })
    .start();
}

fn create_room_view<'n>() -> Node<'n, State, AppState<State>> {
    dynamic(|s: &mut State, _: &mut AppState<State>| {
        column_spaced(
            10.,
            vec![
                row_spaced(
                    10.,
                    vec![
                        if let Some(our_node_id) = s.our_node_id {
                            text(
                                id!(),
                                format!("Your room ID: {}...", our_node_id.fmt_short()),
                            )
                            .finish()
                        } else {
                            text(id!(), "Room ID loading...").finish()
                        },
                        button(id!(), binding!(State, paste_button))
                            .corner_rounding(10.)
                            .fill(C_1)
                            .label(move |_| {
                                svg(id!(), include_str!("assets/copy.svg"))
                                    .fill(Color::WHITE)
                                    .finish()
                                    .width(20.)
                                    .height(20.)
                            })
                            .on_click(|s, _app| {
                                s.copy_node_id();
                            })
                            .finish()
                            .height(40.)
                            .width(40.),
                    ],
                ),
                button(id!(), binding!(State, cancel_button))
                    .corner_rounding(10.)
                    .fill(C_1)
                    .text_label("Cancel")
                    .on_click(|s, _app| {
                        s.room_state = RoomState::Select;
                    })
                    .finish()
                    .height(40.)
                    .width(80.),
            ],
        )
    })
}

fn join_room_view<'n>() -> Node<'n, State, AppState<State>> {
    dynamic(|s: &mut State, _: &mut AppState<State>| {
        column_spaced(
            10.,
            vec![
                match s.remote_node_id {
                    Some(Ok(remote)) => group(vec![
                        text(id!(), format!("{}...", remote.fmt_short()))
                            .fill(Color::WHITE)
                            .finish()
                            .pad(10.),
                        button(id!(), binding!(State, connect_button))
                            .corner_rounding(10.)
                            .fill(C_0)
                            .idle_text_fill(Color::WHITE)
                            .text_label(if !s.calls.is_empty() {
                                "Connecting..."
                            } else {
                                "Connect"
                            })
                            .on_click(|s, _app| {
                                s.connect();
                            })
                            .finish()
                            .height(40.)
                            .width(120.),
                    ]),
                    Some(Err(ref error)) => column_spaced(
                        10.,
                        vec![
                            text(id!(), format!("Invalid node ID: {}", error))
                                .fill(Color::WHITE)
                                .finish()
                                .pad(10.),
                            button(id!(), binding!(State, okay_button))
                                .corner_rounding(10.)
                                .fill(C_1)
                                .text_label("Okay")
                                .on_click(|s, _app| {
                                    s.remote_node_id = None;
                                })
                                .finish()
                                .height(40.)
                                .width(80.),
                        ],
                    )
                    .pad(20.)
                    .attach_under(rect(id!()).fill(C_2).corner_rounding(20.).finish()),
                    None => row_spaced(
                        10.,
                        vec![
                            text(id!(), "Paste your room ID").finish(),
                            button(id!(), binding!(State, paste_button))
                                .corner_rounding(10.)
                                .fill(C_1)
                                .label(move |_| {
                                    svg(id!(), include_str!("assets/paste.svg"))
                                        .fill(Color::WHITE)
                                        .finish()
                                        .width(20.)
                                        .height(20.)
                                })
                                .on_click(|s, _app| {
                                    s.paste_node_id();
                                })
                                .finish()
                                .height(40.)
                                .width(40.),
                        ],
                    ),
                },
                button(id!(), binding!(State, cancel_button))
                    .corner_rounding(10.)
                    .fill(C_1)
                    .text_label("Cancel")
                    .on_click(|s, _app| {
                        s.room_state = RoomState::Select;
                        s.abort_all();
                    })
                    .finish()
                    .height(40.)
                    .width(80.),
            ],
        )
    })
}

fn active_room_view<'n>() -> Node<'n, State, AppState<State>> {
    dynamic(|s: &mut State, _: &mut AppState<State>| {
        column_spaced(
            15.,
            vec![
                text(id!(), "Active Room").fill(Color::WHITE).finish(),
                column_spaced(
                    15.,
                    vec![
                        text(id!(), "Participants").fill(Color::WHITE).finish(),
                        column_spaced(8., {
                            let participants: Vec<_> = s
                                .our_node_id
                                .iter()
                                .map(|our_node_id| {
                                    row_spaced(
                                        10.,
                                        vec![
                                            text(id!(), format!("{}...", our_node_id.fmt_short()))
                                                .fill(Color::WHITE)
                                                .finish(),
                                            text(id!(), "You").fill(C_G).finish(),
                                        ],
                                    )
                                    .pad(12.)
                                    .attach_under(
                                        rect(id!()).fill(C_2).corner_rounding(8.).finish(),
                                    )
                                })
                                .chain(s.calls.iter().enumerate().filter_map(
                                    |(i, (node_id, call_state))| match call_state {
                                        CallState::Aborted => None,
                                        _ => {
                                            let (status_text, status_color) = match call_state {
                                                CallState::Incoming => ("Joining...", Color::WHITE),
                                                CallState::Calling => ("Calling...", Color::WHITE),
                                                CallState::Active => ("Connected", C_G),
                                                CallState::Aborted => ("", Color::TRANSPARENT),
                                            };
                                            Some(
                                                row_spaced(
                                                    10.,
                                                    vec![
                                                        text(
                                                            id!(i as u64),
                                                            format!("{}...", node_id.fmt_short()),
                                                        )
                                                        .fill(Color::WHITE)
                                                        .finish(),
                                                        text(id!(i as u64), status_text)
                                                            .fill(status_color)
                                                            .finish(),
                                                    ],
                                                )
                                                .pad(12.)
                                                .attach_under(
                                                    rect(id!(i as u64))
                                                        .fill(C_2)
                                                        .corner_rounding(8.)
                                                        .finish(),
                                                ),
                                            )
                                        }
                                    },
                                ))
                                .collect();

                            if participants.is_empty() {
                                vec![
                                    text(id!(), "Waiting for participants...")
                                        .fill(Color::WHITE)
                                        .finish()
                                        .pad(12.)
                                        .attach_under(
                                            rect(id!()).fill(C_2).corner_rounding(8.).finish(),
                                        ),
                                ]
                            } else {
                                participants
                            }
                        }),
                    ],
                )
                .pad(20.)
                .attach_under(rect(id!()).fill(C_1).corner_rounding(10.).finish()),
                button(id!(), binding!(State, cancel_button))
                    .corner_rounding(10.)
                    .fill(C_1)
                    .text_label("Leave Room")
                    .on_click(|s, _app| {
                        for (node_id, _) in s.calls.clone() {
                            s.cmd(Command::Abort { node_id });
                        }
                        s.calls.clear();
                        s.room_state = RoomState::Select;
                    })
                    .finish()
                    .height(40.)
                    .width(120.),
            ],
        )
    })
}
