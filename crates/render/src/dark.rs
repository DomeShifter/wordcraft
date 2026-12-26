//! The colours of a dark page (StarDocs 0074) and of a coloured screen paper (0075): fills stay
//! dark on a dark page, and every text is readable on what is really behind it. A page drawn as
//! stored passes through here unchanged.
use super::{Affine, Arc, Document, Draw, HashMap, Mutex, Pixmap, RenderOptions, Rgb, ShapeKind, contrast, kurbo, media, shape_path};

/// The contrast dark-page text gets at least, unless the author's own colours had less (WCAG AA).
const READABLE: f32 = 4.5;
/// A see-through picture whose visible parts have less contrast with the page than this is hard to see.
const VISIBLE: f32 = 3.0;
/// Steps from the turned colour to white or black.
const STEPS: u32 = 64;
/// From this opacity a picture is what the eye sees behind a text.
const COVERS: f32 = 0.5;

/// Whether `doc` brings its own page: a page colour other than white, or a picture behind the page.
/// Such a document is drawn as it is stored, also where pages are dark.
pub fn has_own_page(doc: &Document) -> bool {
    doc.settings.page_picture.is_some() || doc.settings.page_color.is_some_and(|c| c != Rgb::WHITE)
}

/// How the pages are drawn on this screen (StarDocs 0075).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageLook {
    /// As the document stores them.
    #[default]
    Stored,
    /// On this dark paper, the colours turned.
    Dark(Rgb),
    /// On this light paper, the colours as stored.
    Light(Rgb),
}

/// What lies behind a point: the stored colour there and the one on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Back {
    Colour {
        stored: Rgb,
        screen: Rgb,
    },
    /// A picture, which keeps its colours: so does the text on it.
    Picture,
}

impl RenderOptions {
    /// Draws the page by `look`.
    pub fn set_page(&mut self, look: PageLook) {
        self.dark = matches!(look, PageLook::Dark(_));
        self.light_paper = None;
        match look {
            PageLook::Stored => {}
            PageLook::Dark(p) => self.dark_paper = p,
            PageLook::Light(p) => self.light_paper = Some(p),
        }
    }

    /// Whether text takes its colour from what is behind it, so that this has to be kept.
    pub(crate) fn recolours(&self) -> bool {
        self.dark || self.light_paper.is_some()
    }

    /// The on-screen colour of a fill (a cell, a paragraph, a highlight, commented text). On a dark
    /// page: the darker of its own and its turned colour, dimmed when white text can't be read on it.
    pub fn ink_fill(&self, c: Rgb) -> Rgb {
        if !self.dark {
            return c;
        }
        let turned = self.ink(c);
        let darker = if c.luma() <= turned.luma() { c } else { turned };
        if contrast(Rgb::WHITE, darker) >= READABLE { darker } else { self.ink_bg(c) }
    }

    /// The on-screen colour of text (its underline, an equation) stored as `c`, over `back`. On a
    /// light paper nothing is turned, so the stored colour is the first one tried.
    pub(crate) fn ink_over(&self, c: Rgb, back: Back) -> Rgb {
        if !self.recolours() {
            return c;
        }
        let Back::Colour { stored, screen } = back else { return c };
        // What the author made hard to see is not made easier.
        let target = contrast(c, stored).min(READABLE);
        let reads = |v: Rgb| contrast(v, screen) >= target;
        let turned = self.ink(c);
        if reads(turned) {
            return turned;
        }
        if reads(c) {
            return c;
        }
        let end = if contrast(Rgb::WHITE, screen) >= contrast(Rgb::BLACK, screen) { Rgb::WHITE } else { Rgb::BLACK };
        let step = |k: u32| {
            let f = |a: u8, b: u8| ((u32::from(a) * (STEPS - k) + u32::from(b) * k + STEPS / 2) / STEPS) as u8;
            Rgb(f(turned.0, end.0), f(turned.1, end.1), f(turned.2, end.2))
        };
        (1..STEPS).map(step).find(|v| reads(*v)).unwrap_or(end)
    }
}

/// One fill or picture drawn on the page so far, in its own frame.
struct Noted<'a> {
    /// Page points to the frame's; `None` where they are the same.
    into: Option<Affine>,
    clip: Option<usize>,
    draw: &'a Draw,
}

struct Clip {
    into: Option<Affine>,
    rect: wordcraft_geom::Rect,
    outer: Option<usize>,
}

/// The fills and pictures drawn so far on a page, in drawing order. Nothing is kept for one drawn
/// as stored. They are noted whether or not the tile being drawn shows them, so that a page drawn
/// in tiles comes out as the whole one.
#[derive(Default)]
pub(crate) struct Behind<'a> {
    noted: Vec<Noted<'a>>,
    clips: Vec<Clip>,
}

fn moved(into: Option<Affine>, p: kurbo::Point) -> wordcraft_geom::Point {
    let q = into.map_or(p, |m| m * p);
    wordcraft_geom::Point::new(q.x as f32, q.y as f32)
}

impl<'a> Behind<'a> {
    /// Notes `draw`, whose frame `into` takes page points to.
    pub(crate) fn note(&mut self, into: Option<Affine>, clip: Option<usize>, draw: &'a Draw) {
        self.noted.push(Noted { into, clip, draw });
    }

    pub(crate) fn clip(&mut self, into: Option<Affine>, rect: wordcraft_geom::Rect, outer: Option<usize>) -> usize {
        self.clips.push(Clip { into, rect, outer });
        self.clips.len() - 1
    }

    fn shown(&self, mut clip: Option<usize>, p: kurbo::Point) -> bool {
        while let Some(c) = clip.and_then(|i| self.clips.get(i)) {
            if !c.rect.contains(moved(c.into, p)) {
                return false;
            }
            clip = c.outer;
        }
        true
    }

    /// What is behind page point `p`, searched from the last thing drawn to the first that covers.
    pub(crate) fn at(&self, doc: &Document, opts: &RenderOptions, p: kurbo::Point) -> Back {
        let mut through: Vec<(Rgb, Rgb, f32)> = Vec::new();
        for n in self.noted.iter().rev() {
            let q = moved(n.into, p);
            let hit = match n.draw {
                Draw::Image { .. } => {
                    if picture_covers(doc, opts, n.draw, q) && self.shown(n.clip, p) {
                        return Back::Picture;
                    }
                    continue;
                }
                Draw::Fill { rect, color, alpha, .. } if rect.contains(q) => Some((*color, opts.ink_fill(*color), *alpha)),
                Draw::Shape { rect, kind, fill: Some(fill), corner, .. } if *kind != ShapeKind::Line && rect.contains(q) => {
                    in_shape(rect, *kind, *corner, q).then(|| {
                        let (c, a) = fill.at(q.x, q.y);
                        (c, opts.ink(c), a)
                    })
                }
                Draw::Path { segs, fill: Some(fill), .. } => {
                    let path = wordcraft_layout::display::seg_path(segs);
                    kurbo::Shape::contains(&path, kurbo::Point::new(q.x.into(), q.y.into())).then(|| {
                        let (c, a) = fill.at(q.x, q.y);
                        (c, opts.ink(c), a)
                    })
                }
                _ => None,
            };
            let Some((stored, screen, alpha)) = hit.filter(|_| self.shown(n.clip, p)) else { continue };
            let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
            through.push((stored, screen, alpha));
            if alpha >= 1.0 {
                break;
            }
        }
        // Only a page without its own colour comes here, so the paper was stored as white.
        let stored = opts.read_paper.unwrap_or(opts.paper);
        let (mut s, mut o) = (stored, opts.blank_paper());
        for (stored, screen, a) in through.iter().rev() {
            s = blend(s, *stored, *a);
            o = blend(o, *screen, *a);
        }
        Back::Colour { stored: s, screen: o }
    }
}

fn blend(under: Rgb, over: Rgb, a: f32) -> Rgb {
    let f = |u: u8, v: u8| (f32::from(u) + (f32::from(v) - f32::from(u)) * a).round().clamp(0.0, 255.0) as u8;
    Rgb(f(under.0, over.0), f(under.1, over.1), f(under.2, over.2))
}

fn in_shape(rect: &wordcraft_geom::Rect, kind: ShapeKind, corner: Option<u32>, p: wordcraft_geom::Point) -> bool {
    kurbo::Shape::contains(&shape_path(kind, super::kurbo_rect(rect), corner), kurbo::Point::new(p.x.into(), p.y.into()))
}

/// Whether `draw` (an image) is what the eye sees at `p`: not beside it, nor through its clear parts.
fn picture_covers(doc: &Document, opts: &RenderOptions, draw: &Draw, p: wordcraft_geom::Point) -> bool {
    let Draw::Image { rect, media, crop, alpha, fx, .. } = draw else { return false };
    if !rect.contains(p) || *alpha < COVERS || rect.w <= 0.0 || rect.h <= 0.0 {
        return false;
    }
    if media::vector_for(doc, media).is_some() {
        return true;
    }
    let Some(pm) = media::pixmap_for(doc, media, *fx) else { return false };
    if on_white(doc, opts, media, *fx, &pm) {
        return true;
    }
    let [cl, ct, vis_w, vis_h] = wordcraft_metafile::crop_window(*crop);
    let (u, v) = (f64::from((p.x - rect.x) / rect.w) * vis_w + cl, f64::from((p.y - rect.y) / rect.h) * vis_h + ct);
    let (w, h) = (usize::from(pm.width()), usize::from(pm.height()));
    let at = |t: f64, n: usize| ((t * n as f64).max(0.0) as usize).min(n.saturating_sub(1));
    let a = pm.data().get(at(v, h) * w + at(u, w)).map_or(255, |c| c.a);
    f32::from(a) / 255.0 * *alpha >= COVERS
}

/// Whether a picture gets white behind it on a dark page: it is see-through and part of what shows
/// would hardly be seen there (black lines and letters). Worked out once per picture.
pub(crate) fn on_white(doc: &Document, opts: &RenderOptions, key: &str, fx: wordcraft_doc::picfx::PicFx, pm: &Arc<Pixmap>) -> bool {
    static KNOWN: std::sync::OnceLock<Mutex<media::MediaCache<bool>>> = std::sync::OnceLock::new();
    if !opts.dark {
        return false;
    }
    let Some(bytes) = doc.media.get(key) else { return false };
    let known = KNOWN.get_or_init(|| Mutex::new(media::MediaCache { map: HashMap::new(), bytes: 0 }));
    let paper = opts.blank_paper();
    let name = format!("{key}#{paper:?}{},{}", fx.bright, fx.contrast);
    if let Some(v) = media::lock(known).get(&name, bytes) {
        return v;
    }
    let v = hard_to_see(pm, paper);
    media::lock(known).insert(&name, bytes, v, name.len());
    v
}

fn hard_to_see(pm: &Pixmap, paper: Rgb) -> bool {
    let (mut seen, mut clear, mut lost) = (0usize, 0usize, 0usize);
    for p in pm.data() {
        if p.a < 128 {
            clear += 1;
            continue;
        }
        seen += 1;
        let f = |v: u8| (u32::from(v) * 255 / u32::from(p.a)).min(255) as u8;
        lost += usize::from(contrast(Rgb(f(p.r), f(p.g), f(p.b)), paper) < VISIBLE);
    }
    // A few clear pixels are rounded corners; a few dark ones are a detail.
    clear * 50 > pm.data().len() && lost * 10 > seen
}
