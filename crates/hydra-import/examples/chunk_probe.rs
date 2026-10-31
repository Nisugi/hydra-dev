//! Probe: a log's attack events, chunk by chunk, with who the reader says
//! each belongs to. `chunk_probe <file> [first_prompt] [last_prompt]`.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs
)]
use hydra_model::GameState;
use hydra_protocol::{Frame, Parser};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let from: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let to: usize = std::env::args()
        .nth(3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(usize::MAX);
    let bytes = std::fs::read(&path).unwrap();
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let mut prompt = 0usize;
    for chunk in bytes.chunks(4096).map(Some).chain(std::iter::once(None)) {
        let frames = match chunk {
            Some(c) => parser.push_bytes(c),
            None => parser.finish(),
        };
        for frame in frames {
            if let Frame::Prompt { time, .. } = &frame {
                if prompt + 1 >= from && prompt < to {
                    println!("-- prompt {} time {time}", prompt + 1);
                }
            }
            let is_prompt = matches!(frame, Frame::Prompt { .. });
            state.apply(&frame);
            if !is_prompt {
                continue;
            }
            prompt += 1;
            for facts in state.combat_mut().take_facts() {
                if prompt < from || prompt > to {
                    continue;
                }
                for e in &facts.events {
                    println!(
                        "prompt {prompt}: {} ours={} foreign_caster={} unowned={} orphan={} attacker={:?}",
                        e.name,
                        e.is_ours(),
                        e.foreign_caster,
                        e.unowned,
                        e.orphan,
                        e.attacker.as_ref().map(|a| a.name.clone())
                    );
                }
            }
        }
    }
}
