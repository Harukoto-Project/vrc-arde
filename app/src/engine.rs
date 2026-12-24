//! OSCと交換の処理を回すスレッド。画面がなくても動き、起きたことは Event で知らせる。

use std::net::UdpSocket;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use rosc::{OscMessage, OscPacket, OscType};
use sha2::{Digest, Sha256};

use crate::api::{Api, Error, Profile};
use crate::config::{Config, hex};
use crate::exchange::{Effect, Exchange, Fx, Phase};
use crate::vrchat;

const PREFIX: &str = "/avatar/parameters/ARDE/";
const GIMMICK_VERSION: i32 = 1;

pub enum Event {
    Phase(Phase),
    Matched(Box<Profile>),
    Failed(Error),
    /// ARDEのギミックから値が届いた
    Avatar,
    /// OSCの受信ポートを開けなかった(番号と理由)
    PortBusy(u16, String),
    /// アバターのギミックがアプリより新しい
    GimmickNewer,
}

enum Message {
    Osc(OscMessage),
    Confirm,
    Cancel,
    Done(u64, Box<Result<Profile, Error>>),
}

pub struct Engine {
    inbox: Sender<Message>,
    out: Option<(UdpSocket, u16)>,
}

/// 今いるインスタンスの目印と自分の表示名。room を指定すると VRChat のログを読まない
pub fn room(room: Option<&str>) -> Option<(String, String)> {
    let presence = match room {
        Some(room) => vrchat::Presence { instance: Some(room.to_owned()), name: String::new() },
        None => vrchat::current(),
    };
    let instance = presence.instance?;
    Some((hex(&Sha256::digest(instance.as_bytes())), presence.name))
}

impl Engine {
    pub fn confirm(&self) {
        let _ = self.inbox.send(Message::Confirm);
    }

    pub fn cancel(&self) {
        let _ = self.inbox.send(Message::Cancel);
    }

    /// 終了の直前に呼び、アバターの演出を消す
    pub fn lights_out(&self) {
        if let Some((socket, port)) = &self.out {
            send_fx(socket, *port, Fx::Off);
        }
    }

    pub fn start(config: Arc<Mutex<Config>>, override_room: Option<String>, emit: impl Fn(Event) + Send + 'static) -> Engine {
        let (inbox, messages) = channel();
        let (osc_in, osc_out) = {
            let config = config.lock().unwrap();
            (config.osc_in, config.osc_out)
        };
        let socket = UdpSocket::bind(("127.0.0.1", osc_in));
        let out = match socket {
            Ok(socket) => {
                let receiver = socket.try_clone().expect("UDPソケットを複製できません");
                let sender = inbox.clone();
                thread::spawn(move || receive(&receiver, &sender));
                Some((socket, osc_out))
            }
            Err(error) => {
                emit(Event::PortBusy(osc_in, error.to_string()));
                None
            }
        };
        let engine = Engine {
            inbox: inbox.clone(),
            out: out.as_ref().and_then(|(socket, port)| Some((socket.try_clone().ok()?, *port))),
        };
        let runner = Runner { config, override_room, out, inbox, emit, exchange: Exchange::default(), room: None };
        thread::spawn(move || runner.run(&messages));
        engine
    }
}

fn receive(socket: &UdpSocket, inbox: &Sender<Message>) {
    let mut buffer = [0u8; rosc::decoder::MTU * 4];
    loop {
        // Windowsでは相手のポートが閉じていると受信がエラーになるので、続ける
        let Ok(length) = socket.recv(&mut buffer) else { continue };
        if let Ok((_, packet)) = rosc::decoder::decode_udp(&buffer[..length])
            && !forward(packet, inbox)
        {
            return;
        }
    }
}

fn forward(packet: OscPacket, inbox: &Sender<Message>) -> bool {
    match packet {
        OscPacket::Message(message) => {
            let wanted = message.addr.starts_with(PREFIX) || message.addr == "/avatar/change";
            !wanted || inbox.send(Message::Osc(message)).is_ok()
        }
        OscPacket::Bundle(bundle) => bundle.content.into_iter().all(|packet| forward(packet, inbox)),
    }
}

fn send_fx(socket: &UdpSocket, port: u16, fx: Fx) {
    let packet = OscPacket::Message(OscMessage { addr: format!("{PREFIX}Fx"), args: vec![OscType::Int(fx as i32)] });
    if let Ok(bytes) = rosc::encoder::encode(&packet) {
        let _ = socket.send_to(&bytes, ("127.0.0.1", port));
    }
}

struct Runner<F> {
    config: Arc<Mutex<Config>>,
    override_room: Option<String>,
    out: Option<(UdpSocket, u16)>,
    inbox: Sender<Message>,
    emit: F,
    exchange: Exchange,
    /// 申し込み中のインスタンス(取り消しに使う)
    room: Option<String>,
}

impl<F: Fn(Event)> Runner<F> {
    fn run(mut self, messages: &Receiver<Message>) {
        let (mut touch, mut own_hand) = (false, false);
        let mut avatar = false;
        let mut effects = Vec::new();
        loop {
            let message = match self.exchange.deadline() {
                Some(at) => messages.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let phase = self.exchange.phase();
            let now = Instant::now();
            match message {
                Ok(Message::Osc(message)) => {
                    let value = message.args.into_iter().next();
                    let Some(name) = message.addr.strip_prefix(PREFIX) else {
                        self.exchange.reset(&mut effects);
                        self.apply(&mut effects, phase);
                        continue;
                    };
                    if !avatar {
                        avatar = true;
                        (self.emit)(Event::Avatar);
                    }
                    match (name, value) {
                        ("Touch", Some(OscType::Bool(value))) => {
                            touch = value;
                            let solo = self.config.lock().unwrap().solo;
                            self.exchange.touch(now, touch || (solo && own_hand), &mut effects);
                        }
                        ("Self", Some(OscType::Bool(value))) => {
                            own_hand = value;
                            if self.config.lock().unwrap().solo {
                                self.exchange.touch(now, touch || own_hand, &mut effects);
                            }
                        }
                        ("Menu", Some(OscType::Int(1))) => self.exchange.confirm(&mut effects),
                        ("Menu", Some(OscType::Int(2))) => self.exchange.reset(&mut effects),
                        ("Version", Some(OscType::Int(version))) if version > GIMMICK_VERSION => {
                            (self.emit)(Event::GimmickNewer);
                        }
                        _ => {}
                    }
                }
                Ok(Message::Confirm) => self.exchange.confirm(&mut effects),
                Ok(Message::Cancel) => self.exchange.reset(&mut effects),
                Ok(Message::Done(attempt, result)) => {
                    let result = *result;
                    if self.exchange.finished(now, attempt, result.is_ok(), &mut effects) {
                        (self.emit)(match result {
                            Ok(partner) => Event::Matched(Box::new(partner)),
                            Err(error) => Event::Failed(error),
                        });
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.exchange.tick(now, &mut effects),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.apply(&mut effects, phase);
        }
    }

    fn apply(&mut self, effects: &mut Vec<Effect>, previous: Phase) {
        // 失敗の知らせより先に状態の変化を伝えないように、ここで最後にまとめて出す
        for effect in effects.drain(..) {
            match effect {
                Effect::Fx(fx) => {
                    if let Some((socket, port)) = &self.out {
                        send_fx(socket, *port, fx);
                    }
                }
                Effect::Request(attempt) => self.request(attempt),
                Effect::Cancel => {
                    if let Some(room) = self.room.clone() {
                        let api = Api::new(&self.config.lock().unwrap());
                        thread::spawn(move || api.cancel(&room));
                    }
                }
            }
        }
        if self.exchange.phase() != previous {
            (self.emit)(Event::Phase(self.exchange.phase()));
        }
    }

    fn request(&mut self, attempt: u64) {
        let Some((room, name)) = room(self.override_room.as_deref()) else {
            let error = Error::Api("no_instance".into());
            let _ = self.inbox.send(Message::Done(attempt, Box::new(Err(error))));
            return;
        };
        self.room = Some(room.clone());
        let api = Api::new(&self.config.lock().unwrap());
        let inbox = self.inbox.clone();
        thread::spawn(move || {
            let _ = inbox.send(Message::Done(attempt, Box::new(api.exchange(&room, &name))));
        });
    }
}
