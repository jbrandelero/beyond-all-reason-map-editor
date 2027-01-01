//! Undo that keeps one copy of the last state and stores only the tiles that changed.

use crate::doc::*;
use rayon::prelude::*;

const TILE: usize = 64;
const LIMIT: usize = 600 << 20;

struct Diff<T>(Vec<(u32, Vec<T>, Vec<T>)>);

fn rows(t: usize, w: usize, len: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    let (tw, h) = (w.div_ceil(TILE), len / w);
    let (tx, ty) = (t % tw * TILE, t / tw * TILE);
    (ty..(ty + TILE).min(h)).map(move |y| y * w + tx..y * w + (tx + TILE).min(w))
}

fn copy_tile<T: Copy>(v: &mut [T], src: &[T], t: usize, w: usize) {
    let mut k = 0;
    for r in rows(t, w, v.len()) {
        let l = r.len();
        v[r].copy_from_slice(&src[k..k + l]);
        k += l;
    }
}

impl<T: Copy + PartialEq + Send + Sync> Diff<T> {
    /// Finds the tiles of `new` that differ and brings `old` up to date.
    fn take(old: &mut [T], new: &[T], w: usize) -> Self {
        let n = w.div_ceil(TILE) * (new.len() / w).div_ceil(TILE);
        let o = &*old;
        let tiles: Vec<_> = (0..n)
            .into_par_iter()
            .filter(|&t| rows(t, w, new.len()).any(|r| o[r.clone()] != new[r]))
            .map(|t| {
                let get = |v: &[T]| rows(t, w, v.len()).flat_map(|r| v[r].to_vec()).collect::<Vec<T>>();
                (t as u32, get(o), get(new))
            })
            .collect();
        for (t, _, b) in &tiles {
            copy_tile(old, b, *t as usize, w);
        }
        Diff(tiles)
    }
    fn put(&self, v: &mut [T], w: usize, back: bool) {
        for (t, a, b) in &self.0 {
            copy_tile(v, if back { a } else { b }, *t as usize, w);
        }
    }
    fn bytes(&self) -> usize {
        self.0.iter().map(|t| t.1.len() * 2 * size_of::<T>()).sum()
    }
}

struct Edit {
    h: Diff<f32>,
    paint: Diff<[u8; 4]>,
    types: Diff<u8>,
    grass: Diff<u8>,
    gloss: Diff<u8>,
    meta: Option<(Meta, Meta)>,
    assets: Option<(Assets, Assets)>,
}

enum Step {
    Edit(Box<Edit>),
    /// The document was replaced by one of another size.
    Swap(Box<Doc>, Box<Doc>),
}

impl Step {
    fn bytes(&self) -> usize {
        match self {
            Step::Edit(e) => e.h.bytes() + e.paint.bytes() + e.types.bytes() + e.grass.bytes() + e.gloss.bytes(),
            Step::Swap(a, b) => (a.h.len() + b.h.len()) * 9,
        }
    }
}

pub struct History {
    shadow: Doc,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl History {
    pub fn new(doc: &Doc) -> Self {
        History { shadow: doc.clone(), undo: vec![], redo: vec![] }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Records everything that changed since the last commit. False when nothing did.
    pub fn commit(&mut self, doc: &Doc) -> bool {
        let s = &mut self.shadow;
        let step = if (doc.meta.sx, doc.meta.sz) != (s.meta.sx, s.meta.sz) {
            Step::Swap(Box::new(std::mem::replace(s, doc.clone())), Box::new(doc.clone()))
        } else {
            let mx = doc.mx();
            let same = s.assets.same(&doc.assets);
            let e = Edit {
                h: Diff::take(&mut s.h, &doc.h, mx + 1),
                paint: Diff::take(&mut s.paint, &doc.paint, mx),
                types: Diff::take(&mut s.types, &doc.types, mx / 2),
                grass: Diff::take(&mut s.grass, &doc.grass, mx / 4),
                gloss: Diff::take(&mut s.gloss, &doc.gloss, mx / 2),
                meta: (s.meta != doc.meta).then(|| (std::mem::replace(&mut s.meta, doc.meta.clone()), doc.meta.clone())),
                assets: (!same).then(|| (std::mem::replace(&mut s.assets, doc.assets.clone()), doc.assets.clone())),
            };
            if e.h.0.is_empty() && e.paint.0.is_empty() && e.types.0.is_empty() && e.grass.0.is_empty() && e.gloss.0.is_empty() && e.meta.is_none() && e.assets.is_none() {
                return false;
            }
            Step::Edit(Box::new(e))
        };
        self.undo.push(step);
        self.redo.clear();
        let mut total = 0;
        let keep = self.undo.iter().rev().take_while(|s| { total += s.bytes(); total < LIMIT }).count().max(1);
        self.undo.drain(..self.undo.len() - keep);
        true
    }
    pub fn undo(&mut self, doc: &mut Doc) -> bool {
        self.commit(doc);
        let Some(s) = self.undo.pop() else { return false };
        self.put(&s, doc, true);
        self.redo.push(s);
        true
    }
    pub fn redo(&mut self, doc: &mut Doc) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.put(&s, doc, false);
        self.undo.push(s);
        true
    }
    fn put(&mut self, s: &Step, doc: &mut Doc, back: bool) {
        let pick = |p: &(Meta, Meta)| if back { p.0.clone() } else { p.1.clone() };
        match s {
            Step::Swap(a, b) => {
                *doc = if back { (**a).clone() } else { (**b).clone() };
                self.shadow = doc.clone();
            }
            Step::Edit(e) => {
                for d in [doc, &mut self.shadow] {
                    let mx = d.mx();
                    e.h.put(&mut d.h, mx + 1, back);
                    e.paint.put(&mut d.paint, mx, back);
                    e.types.put(&mut d.types, mx / 2, back);
                    e.grass.put(&mut d.grass, mx / 4, back);
                    e.gloss.put(&mut d.gloss, mx / 2, back);
                    if let Some(m) = &e.meta {
                        d.meta = pick(m);
                    }
                    if let Some(m) = &e.assets {
                        d.assets = if back { m.0.clone() } else { m.1.clone() };
                    }
                }
            }
        }
    }
}
