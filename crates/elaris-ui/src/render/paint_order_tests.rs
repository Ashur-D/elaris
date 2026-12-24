//! Random overlapping shapes drawn by the GPU with its batching, against the CPU painter, which
//! draws the same list strictly one shape after the other.

use super::*;
use crate::pixels::Pixels as Image;
use crate::window::damage::{Damage, GlyphAtlas, Plan};
use crate::{Color, Cx, El, Env, Runtime, TextStyle, el, text};

const SIZE: (u32, u32) = (240, 180);
const CLEAR: [f32; 4] = [0.1, 0.12, 0.16, 1.0];
const STRIDE: usize = SIZE.0 as usize * 4;
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
/// The most a channel of the GPU's picture may differ from the CPU's. The two round coverage and
/// blending a level apart; a shape out of order or from the wrong page differs by far more.
const LIMIT: u8 = 3;

fn view((wide, small): &(Image, Image), _: &mut Cx<(Image, Image)>) -> El {
    let (red, green, blue) = (
        Color { r: 0.9, g: 0.2, b: 0.15, a: 1.0 },
        Color { r: 0.2, g: 0.8, b: 0.35, a: 0.7 },
        Color { r: 0.2, g: 0.4, b: 0.95, a: 1.0 },
    );
    let mut root = el().size(512.0, 512.0)
        .child(el().absolute(0.0, 0.0).size(60.0, 40.0).fill(red))
        .child(el().absolute(0.0, 0.0).size(70.0, 44.0).fill(green).radius(12.0).border(3.0, Color::WHITE))
        .child(el().absolute(40.0, 40.0).size(50.0, 36.0).fill(blue).radius(8.0).shadow(5.0, 14.0, Color::BLACK))
        .child(el().absolute(0.0, 0.0).size(72.0, 48.0).linear_gradient(35.0, [(0.0, red), (1.0, blue)]))
        // As wide as its pixels, so it is drawn from all of them: too many for the shared page.
        .child(el().absolute(0.0, 0.0).size(2048.0, 20.0).pixels(wide))
        .child(el().absolute(0.0, 0.0).size(32.0, 32.0).pixels(small));
    for i in 0..24 {
        root = root.child(
            text("ABCDEFGHIJKLMN")
                .absolute(4.0, (i * 8) as f32)
                .font(TextStyle::new(150.0 + i as f32 * 2.0, 700.0))
                .color([Color::WHITE, green, red][i % 3]),
        );
    }
    root
}

/// A runtime holding every shape, and the shapes the lists are made of, those that draw alike
/// (one kind from one page) together.
fn samples() -> (Runtime<(Image, Image)>, Vec<Vec<Instance>>) {
    let (wide, small) = (Image::new(), Image::new());
    wide.set(2048, 1, (0..2048u32).flat_map(|x| [x as u8, 255 - x as u8, 90, 255]).collect());
    small.set(32, 32, (0..1024u32).flat_map(|i| if (i % 32 / 8 + i / 256) % 2 == 0 { [250, 220, 40, 255] } else { [40, 30, 90, 255] }).collect());
    let mut rt = Runtime::new((wide, small), view, (512.0, 512.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let mut groups = std::collections::BTreeMap::<(u32, u32), Vec<Instance>>::new();
    for i in &rt.instances {
        let page = match i.kind() {
            Some(Kind::Layer | Kind::LayerEnd) | None => continue,
            Some(Kind::Glyph) if !(20.0..=150.0).contains(&i.rect[2]) => continue,
            Some(Kind::Glyph) => i.params[2] as u32,
            Some(Kind::Image) => i.params[0] as u32,
            Some(_) => 0,
        };
        groups.entry((i.params[1] as u32, page)).or_default().push(*i);
    }
    for (&(kind, _), group) in &mut groups {
        if kind == Kind::Glyph.as_u32() {
            let step = (group.len() / 3).max(1);
            *group = group.iter().copied().step_by(step).take(3).collect();
        }
    }
    for kind in [Kind::Image, Kind::Glyph] {
        let pages = groups.keys().filter(|k| k.0 == kind.as_u32()).count();
        assert!(pages >= 2, "{kind:?} shapes must come from two pages, or nothing rebinds: {pages}");
    }
    (rt, groups.into_values().collect())
}

/// The same numbers on every run and every machine (xorshift64).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    /// `shape` with its corner moved by whole pixels onto the surface, one in four clipped.
    fn place(&mut self, mut shape: Instance) -> Instance {
        let mut to = |at: f32, length: f32, side: u32| {
            let centre = self.below(side as usize) as f32;
            (centre - length * 0.5 - at).round()
        };
        let (dx, dy) = (to(shape.rect[0], shape.rect[2], SIZE.0), to(shape.rect[1], shape.rect[3], SIZE.1));
        shape.translate_geometry(dx, dy);
        shape.clip = NO_CLIP;
        if self.below(4) == 0 {
            let (x, y) = (self.below(120) as f32, self.below(90) as f32);
            shape.clip = [x, y, x + 40.0 + self.below(120) as f32, y + 30.0 + self.below(90) as f32];
        }
        shape
    }

    fn shape(&mut self, groups: &[Vec<Instance>]) -> Instance {
        let group = &groups[self.below(groups.len())];
        let shape = group[self.below(group.len())];
        self.place(shape)
    }
}

fn is_mark(i: &Instance) -> bool {
    matches!(i.kind(), Some(Kind::Layer | Kind::LayerEnd))
}

/// Six lists of about 48 shapes, each followed by five frames that change one thing.
fn frames(groups: &[Vec<Instance>]) -> Vec<Vec<Instance>> {
    let mut random = Random(SEED);
    let mut frames = Vec::new();
    for n in 0..6 {
        let mut list = Vec::new();
        while list.len() < 48 {
            let group = &groups[random.below(groups.len())];
            for _ in 0..=random.below(4) {
                let shape = group[random.below(group.len())];
                list.push(random.place(shape));
            }
        }
        // No, one or two groups, the second inside the first.
        let a = random.below(12);
        let b = a + 2 + random.below(10);
        let c = b + 2 + random.below(10);
        let d = c + 2 + random.below(10);
        for (begin, end) in [(a, d), (b, c)].into_iter().take(n % 3).rev() {
            let opacity = 0.4 + random.below(50) as f32 * 0.01;
            list.insert(end, Instance::end_layer());
            list.insert(begin, Instance::begin_layer([0.0, 0.0, SIZE.0 as f32, SIZE.1 as f32], NO_CLIP, LayerSpec { opacity, ..LayerSpec::default() }));
        }
        frames.push(list.clone());
        for _ in 1..6 {
            let at = loop {
                let at = random.below(list.len() - 1);
                if !is_mark(&list[at]) && !is_mark(&list[at + 1]) {
                    break at;
                }
            };
            match random.below(5) {
                0 => list.swap(at, at + 1),
                1 => {
                    list.remove(at);
                }
                2 => list.insert(at, random.shape(groups)),
                3 => list[at].scale_opacity(0.5),
                _ => list[at] = random.shape(groups),
            }
            frames.push(list.clone());
        }
    }
    frames
}

/// The list as a batcher that sorted by the bound page would draw it, layers kept where they are.
fn by_page(list: &[Instance]) -> Vec<Instance> {
    let mut out = list.to_vec();
    for run in out.split_mut(is_mark) {
        run.sort_by_key(|i| match i.kind() {
            Some(Kind::Image) => i.params[0] as u32,
            Some(Kind::Glyph) if i.params[2] > 0.0 => 100 + i.params[2] as u32,
            _ => 0,
        });
    }
    out
}

fn cpu(rt: &Runtime<(Image, Image)>, list: &[Instance]) -> Vec<u8> {
    let mut pixels = vec![0; STRIDE * SIZE.1 as usize];
    let scene = cpu_boot::Scene::new(list, &rt.text.atlas, &rt.images, SIZE, CLEAR).lcd(false);
    cpu_boot::paint(&scene, &mut cpu_boot::Target::new(&mut pixels, SIZE.0, SIZE.1), 1).expect("the CPU paints every shape here");
    pixels
}

fn compare(cpu: &[u8], gpu: &[u8]) -> cpu_boot::Drift {
    cpu_boot::drift(cpu_boot::Pixels::bgra(cpu, SIZE.0, SIZE.1, STRIDE), cpu_boot::Pixels::rgba(gpu, SIZE.0, SIZE.1, STRIDE))
}

/// The pixel that differs most and the shapes that reach it.
fn worst(cpu: &[u8], gpu: &[u8], list: &[Instance]) -> String {
    let apart = |p: usize| [(0, 2), (1, 1), (2, 0), (3, 3)].map(|(c, g)| cpu[p * 4 + c].abs_diff(gpu[p * 4 + g])).into_iter().max();
    let p = (0..cpu.len() / 4).max_by_key(|&p| apart(p)).unwrap();
    let (x, y) = ((p % SIZE.0 as usize) as i32, (p / SIZE.0 as usize) as i32);
    let mut out = format!("at ({x}, {y}) CPU BGRA {:?}, GPU RGBA {:?}, under", &cpu[p * 4..p * 4 + 4], &gpu[p * 4..p * 4 + 4]);
    for (n, i) in list.iter().enumerate() {
        let [x0, y0, x1, y1] = i.pixel_bounds(SIZE.0 as i32, SIZE.1 as i32);
        if is_mark(i) || (x >= x0 && x < x1 && y >= y0 && y < y1) {
            out += &format!("\n  {n}: {:?} rect {:?} clip {:?} params {:?}", i.kind().unwrap(), i.rect, i.clip, i.params);
        }
    }
    out
}

#[test]
fn batched_shapes_land_in_paint_order() {
    let Some(gpu) = Gpu::test_headless() else { return };
    for partial_frames in [false, true] {
        let (mut rt, groups) = samples();
        let frames = frames(&groups);
        // Painted before the first upload, which frees the CPU's copy of the image pages.
        let expected: Vec<_> = frames.iter().map(|list| cpu(&rt, list)).collect();
        if !partial_frames {
            let careless: Vec<_> = frames.iter().zip(&expected).map(|(list, want)| {
                let mut other = cpu(&rt, &by_page(list));
                // `compare` takes the second picture as RGBA.
                other.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
                compare(want, &other)
            }).collect();
            let least = careless.iter().map(|d| d.over_two).min().unwrap();
            println!("paint order: drawn by page, at least {least} px of each frame differ");
            assert!(least > 500, "the shapes must overlap enough for their order to show: {least}");
        }
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        renderer.set_srgb_blend(true);
        renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
        let target = Offscreen::new(&gpu.device, SIZE.0, SIZE.1);
        let mut damage = Damage::default();
        let (mut most, mut partial, mut batches) = (0, 0, Vec::new());
        for (n, (list, want)) in frames.iter().zip(&expected).enumerate() {
            renderer.prepare_ui(&gpu.device, &gpu.queue, &mut rt.text.atlas, list, SIZE);
            batches.push(renderer.image_batches.len());
            if partial_frames && let Plan::Part { draw, .. } = damage.plan(list, SIZE, CLEAR, 1, GlyphAtlas::of(&rt.text.atlas), true) {
                renderer.arm_damage(&gpu.device, &gpu.queue, &draw, CLEAR, SIZE, OFFSCREEN_FORMAT, false);
            }
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            renderer.draw(&mut encoder, &target.view, CLEAR);
            partial += usize::from(renderer.damage_drawn() == Ok(KeptDraw::Partial));
            target.copy(&mut encoder);
            renderer.submit(&gpu.queue, encoder);
            let got = target.read(&gpu.device);
            let d = compare(want, &got);
            most = most.max(d.max);
            assert!(d.max <= LIMIT, "seed {SEED:#x}, list {}, frame {}, partial {partial_frames}: {d:?}\n{}", n / 6, n % 6, worst(want, &got, list));
        }
        let (fewest, top) = (batches.iter().min().unwrap(), batches.iter().max().unwrap());
        println!("paint order: partial pass {partial_frames}: max difference {most}, {partial} of {} frames partial, {fewest} to {top} batches a list", frames.len());
        assert!(!partial_frames || partial * 3 >= frames.len(), "too few partial frames to prove anything: {partial}");
    }
}
