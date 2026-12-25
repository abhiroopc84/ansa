//! A click-through confetti canvas on each connected display.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Mutex;
use std::time::Duration;

use ansa_domain::{BuiltinCommand, CommandId};
use rune::{
    Color, Cx, DisplayTarget, El, KeyPolicy, LiveShape, OverlayHandle, OverlayInput, OverlayLevel,
    OverlayOptions, OverlayPlacement, OverlaySpec, Shape, Tx, canvas_live,
};

use crate::Launcher;

const FIRE: f32 = 0.25;
const LIFE: f32 = 3.05;
const DRAG: f32 = 2.6;
const STEP: f32 = 1.0 / 120.0;
const PER_CANNON: usize = 184;
const MAX_BURSTS: usize = 4;
const COLORS: [[f32; 3]; 7] = [
    [1.0, 0.23, 0.19],
    [1.0, 0.58, 0.0],
    [1.0, 0.8, 0.0],
    [0.16, 0.8, 0.25],
    [0.0, 0.48, 1.0],
    [0.69, 0.32, 0.87],
    [1.0, 0.18, 0.33],
];
const STRIP: [[f32; 2]; 4] = [[-8.0, -2.5], [8.0, -2.5], [8.0, 2.5], [-8.0, 2.5]];
const TRIANGLE: [[f32; 2]; 3] = [[-4.5, 4.0], [4.5, 4.0], [0.0, -4.0]];

struct Piece {
    position: [f32; 2],
    velocity: [f32; 2],
    born: f32,
    life: f32,
    kind: PieceKind,
    color: usize,
    scale: f32,
    angle: f32,
    spin: f32,
    flip: f32,
    flip_speed: f32,
}

enum PieceKind {
    Strip,
    Triangle,
    Dot,
}

struct Burst {
    age: f32,
    pieces: Vec<Piece>,
}

impl Burst {
    fn new(mut seed: u64) -> Self {
        // Xorshift cannot advance from zero.
        seed = seed.max(1);
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u32 << 24) as f32
        };
        let mut pieces = Vec::with_capacity(2 * PER_CANNON);
        for (x, aim) in [(0.0, -FRAC_PI_2 + 0.5), (1.0, -FRAC_PI_2 - 0.5)] {
            for _ in 0..PER_CANNON {
                let direction = aim + (random() - 0.5) * 0.6;
                let speed = 3.4 + (random() * 2.0 - 1.0) * 1.6;
                let kind = match random() {
                    roll if roll < 0.62 => PieceKind::Strip,
                    roll if roll < 0.83 => PieceKind::Triangle,
                    _ => PieceKind::Dot,
                };
                pieces.push(Piece {
                    position: [x, 1.0],
                    // Normalize each axis so the fans overlap on ultrawide displays.
                    velocity: [direction.cos() * speed * 0.68, direction.sin() * speed],
                    born: FIRE * (1.0 - random().sqrt()),
                    life: 2.1 + (random() * 2.0 - 1.0) * 0.7,
                    kind,
                    color: (random() * COLORS.len() as f32) as usize,
                    scale: 0.75 + random() * 0.5,
                    angle: random() * TAU,
                    spin: -4.0 + random() * 16.0,
                    flip: random() * TAU,
                    flip_speed: 6.0 + random() * 8.0,
                });
            }
        }
        Self { age: 0.0, pieces }
    }

    fn advance(&mut self, delta: f32) {
        let end = (self.age + delta).min(LIFE);
        while self.age < end {
            let next = (self.age + STEP).min(end);
            let acceleration = gravity(next);
            for piece in &mut self.pieces {
                let dt = next.min(piece.born + piece.life) - self.age.max(piece.born);
                if dt <= 0.0 {
                    continue;
                }
                let damp = (-DRAG * dt).exp();
                piece.velocity[0] *= damp;
                piece.velocity[1] = piece.velocity[1] * damp + acceleration * dt;
                piece.position[0] += (piece.velocity[0] + (piece.flip * 0.5).sin() * 0.014) * dt;
                piece.position[1] += piece.velocity[1] * dt;
                piece.angle += piece.spin * dt;
                piece.flip += piece.flip_speed * dt;
            }
            self.age = next;
        }
        self.pieces
            .retain(|piece| self.age < piece.born + piece.life);
    }

    fn draw(&self, mut shape: Shape, (width, height): (f32, f32)) -> Shape {
        let dot = std::array::from_fn::<_, 10, _>(|i| {
            let (sin, cos) = (i as f32 * TAU / 10.0).sin_cos();
            [3.0 * cos, 3.0 * sin]
        });
        for piece in &self.pieces {
            if self.age < piece.born {
                continue;
            }
            let x = piece.position[0] * width;
            let y = piece.position[1] * height;
            if x < -12.0 || x > width + 12.0 || y < -12.0 || y > height + 12.0 {
                continue;
            }
            let outline: &[[f32; 2]] = match piece.kind {
                PieceKind::Strip => &STRIP,
                PieceKind::Triangle => &TRIANGLE,
                PieceKind::Dot => &dot,
            };
            let (sin, cos) = piece.angle.sin_cos();
            let squash = piece.flip.cos();
            let points: Vec<_> = outline
                .iter()
                .map(|&[local_x, local_y]| {
                    let dx = local_x * piece.scale;
                    let dy = local_y * piece.scale * squash;
                    [x + dx * cos - dy * sin, y + dx * sin + dy * cos]
                })
                .collect();
            let shade = 0.75 + 0.25 * squash.abs();
            let [r, g, b] = COLORS[piece.color];
            let alpha = ((piece.born + piece.life - self.age) / 0.3).clamp(0.0, 1.0);
            shape = shape.fill(
                points,
                Color {
                    r: r * shade,
                    g: g * shade,
                    b: b * shade,
                    a: alpha,
                },
            );
        }
        shape
    }
}

/// Low gravity during the launch gives way to a heavier fall.
fn gravity(age: f32) -> f32 {
    for pair in [(0.0, 0.0), (0.45, 0.2), (1.5, 1.2), (3.0, 2.4)].windows(2) {
        let (start, low) = pair[0];
        let (end, high) = pair[1];
        if age <= end {
            return low + (high - low) * (age - start) / (end - start);
        }
    }
    2.4
}

#[derive(Default)]
pub(crate) struct ConfettiState {
    canvas: LiveShape,
    bursts: Vec<Burst>,
    size: (f32, f32),
    last_frame: Option<f64>,
    handle: Option<OverlayHandle<Self>>,
}

impl ConfettiState {
    fn fire(&mut self, seed: u64, size: (f32, f32), handle: OverlayHandle<Self>) {
        if self.bursts.len() == MAX_BURSTS {
            self.bursts.remove(0);
        }
        self.bursts.push(Burst::new(seed));
        self.size = size;
        self.last_frame = None;
        self.handle = Some(handle);
    }
}

fn view(state: &ConfettiState, _: &mut Cx<ConfettiState>) -> El {
    canvas_live(&state.canvas).w_full().h_full().a11y_hidden()
}

fn poll(state: &mut ConfettiState, now: f64, tx: &mut Tx) -> bool {
    if state.bursts.is_empty() {
        return false;
    }
    let delta = state
        .last_frame
        .replace(now)
        .map_or(0.0, |last| (now - last).clamp(0.0, f64::from(LIFE)) as f32);
    for burst in &mut state.bursts {
        if burst.age + delta >= LIFE {
            burst.pieces.clear();
        } else {
            burst.advance(delta);
        }
    }
    state.bursts.retain(|burst| !burst.pieces.is_empty());
    state.canvas.update(|shape| {
        let shape = shape.view_box(state.size.0, state.size.1);
        state
            .bursts
            .iter()
            .fold(shape, |shape, burst| burst.draw(shape, state.size))
    });
    if state.bursts.is_empty() {
        if let Some(handle) = state.handle.take() {
            handle.hide();
        }
    } else {
        tx.wake_after(Duration::ZERO);
    }
    // The live canvas invalidates its own paint; the view tree does not change.
    false
}

fn overlay_name(slot: usize) -> &'static str {
    // Rune requires static names and rejects duplicates. Reuse each name when
    // the corresponding slot is retargeted after a display is disconnected.
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().expect("confetti overlay names");
    while names.len() <= slot {
        let name = format!("ansa-confetti-{}", names.len()).into_boxed_str();
        names.push(Box::leak(name));
    }
    names[slot]
}

fn overlay_spec(
    slot: usize,
    display: DisplayTarget,
    size: (f32, f32),
) -> OverlaySpec<ConfettiState> {
    OverlaySpec::new(overlay_name(slot), size, view)
        .options(OverlayOptions {
            display,
            placement: Some(OverlayPlacement::FullScreen),
            level: OverlayLevel::AboveStatus,
            input: OverlayInput::None,
            keys: KeyPolicy::None,
            ..Default::default()
        })
        .release_gpu_after(Duration::from_secs(5))
        .poll(poll)
}

impl Launcher {
    pub(crate) fn fire_confetti(&mut self) {
        let mut displays = Vec::new();
        for display in rune::displays() {
            let target = display.id.map_or(DisplayTarget::Primary, DisplayTarget::Id);
            let scale = display.scale as f32;
            let size = (display.size.0 as f32 / scale, display.size.1 as f32 / scale);
            if !displays.iter().any(|(existing, _)| *existing == target) {
                displays.push((target, size));
            }
        }
        if displays.is_empty() {
            displays.push((DisplayTarget::UnderPointer, (1920.0, 1080.0)));
        }
        self.record_use(&CommandId::builtin(BuiltinCommand::Confetti));
        self.dismiss(true);

        for (_, overlay) in self.confetti_overlays.iter().skip(displays.len()) {
            overlay.update(|state, _| {
                state.bursts.clear();
                state.handle = None;
                state.canvas.set(Shape::new());
            });
            overlay.hide();
        }
        for (index, (target, size)) in displays.into_iter().enumerate() {
            let (overlay, moved) =
                if let Some((display, overlay)) = self.confetti_overlays.get_mut(index) {
                    let moved = *display != target;
                    if moved {
                        overlay.set_display(target.clone());
                        *display = target;
                    }
                    (overlay.clone(), moved)
                } else {
                    let overlay_target = target.clone();
                    let overlay = self.handle.overlay(move || {
                        (
                            overlay_spec(index, overlay_target, size),
                            ConfettiState::default(),
                        )
                    });
                    self.confetti_overlays.push((target, overlay.clone()));
                    (overlay, false)
                };
            let seed = (crate::features::unix_now().rotate_left(17)
                ^ self.confetti_fires.rotate_left(32)
                ^ index as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let hide_handle = overlay.clone();
            overlay.update(move |state, tx| {
                if moved {
                    state.bursts.clear();
                }
                state.fire(seed, size, hide_handle);
                tx.wake_after(Duration::ZERO);
            });
            overlay.show();
        }
        self.confetti_fires = self.confetti_fires.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_is_fullscreen_click_through_and_non_activating() {
        let spec = overlay_spec(0, DisplayTarget::Primary, (1920.0, 1080.0));
        assert_eq!(spec.options.placement, Some(OverlayPlacement::FullScreen));
        assert_eq!(spec.options.input, OverlayInput::None);
        assert_eq!(spec.options.keys, KeyPolicy::None);
        assert_ne!(overlay_name(0), overlay_name(1));
    }

    #[test]
    fn burst_starts_in_both_corners_and_spreads_before_expiring() {
        let mut burst = Burst::new(42);
        assert_eq!(burst.pieces.len(), 2 * PER_CANNON);
        assert!(
            burst.pieces[..PER_CANNON]
                .iter()
                .all(|p| p.position == [0.0, 1.0])
        );
        assert!(
            burst.pieces[PER_CANNON..]
                .iter()
                .all(|p| p.position == [1.0, 1.0])
        );
        let mut rows = [false; 3];
        let mut columns = [false; 3];
        for _ in 0..8 {
            burst.advance(0.15);
            for piece in &burst.pieces {
                let [x, y] = piece.position;
                if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
                    rows[(y * 3.0) as usize] = true;
                    columns[(x * 3.0) as usize] = true;
                }
            }
        }
        assert_eq!(rows, [true; 3]);
        assert_eq!(columns, [true; 3]);
        burst.advance(LIFE);
        assert!(burst.pieces.is_empty());
    }

    #[test]
    fn finished_bursts_do_not_clear_a_later_burst() {
        let mut state = ConfettiState {
            bursts: vec![Burst::new(1)],
            size: (1920.0, 1080.0),
            last_frame: Some(0.0),
            ..ConfettiState::default()
        };
        let mut tx = Tx::default();
        poll(&mut state, 0.85, &mut tx);
        state.bursts.push(Burst::new(2));
        poll(&mut state, 3.10, &mut tx);
        assert_eq!(state.bursts.len(), 1);
        poll(&mut state, 4.0, &mut tx);
        assert!(state.bursts.is_empty());
    }
}
