//! With a RAM expansion all of the floor's wall pages are used: the map is cut into regions, and each region has
//! its own choice of sixteen, made from what can be seen from it. The C64 puts the sets together at start.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Tiles along a region's side; the map holds 8 by 8 regions.
pub const REGION: usize = 8;
/// Sets of sixteen at most: what fits where the C64 builds them.
const SETS: usize = 24;

/// The wall page a face shows: for each cell the page of its north/south faces and of its east/west faces, as
/// places in the list of looks. `doors` holds each door's page.
pub struct Faces<'a> {
    pub cells: &'a [u8],
    pub ns: &'a [usize],
    pub ew: &'a [usize],
    pub doors: &'a [usize],
    /// The frame pages, which every set holds in the same places.
    pub jambs: [(usize, usize); 2],
}

/// How often each page is met by rays from the open cells of a region.
fn seen(faces: &Faces, region: usize) -> BTreeMap<usize, u64> {
    let mut count = BTreeMap::new();
    let (left, top) = (region % 8 * REGION, region / 8 * REGION);
    for z in top..top + REGION {
        for x in left..left + REGION {
            if faces.cells[z * 64 + x] != 0 {
                continue;
            }
            for ray in 0..180 {
                let angle = (f64::from(ray) + 0.5) / 180.0 * TAU;
                let (mut px, mut pz) = (x as f64 + 0.5, z as f64 + 0.5);
                let (dx, dz) = (angle.cos() * 0.05, angle.sin() * 0.05);
                let mut last = z * 64 + x;
                for _ in 0..1200 {
                    px += dx;
                    pz += dz;
                    let at = pz as usize * 64 + px as usize;
                    if at == last {
                        continue;
                    }
                    let across = at % 64 != last % 64;
                    last = at;
                    match faces.cells[at] {
                        1..=63 => {
                            let kind = usize::from(faces.cells[at]);
                            *count.entry(if across { faces.ew[kind] } else { faces.ns[kind] }).or_default() += 1;
                            break;
                        }
                        // A door is seen, and may be open.
                        128.. => *count.entry(faces.doors[usize::from(faces.cells[at] - 128)]).or_default() += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    count
}

pub struct Regions {
    /// The set of each of the 64 regions.
    pub of_region: Vec<u8>,
    /// Sixteen pages for each set, and for every page the place in the set that shows it.
    pub sets: Vec<[usize; 16]>,
    pub slot: Vec<Vec<u8>>,
}

/// `looks` holds each page's colours, the sixteen most used first; `apart` says how unlike two of them are.
pub fn choose(faces: &Faces, pages: usize, apart: impl Fn(usize, usize) -> i64) -> Regions {
    let base: [usize; 16] = std::array::from_fn(|i| i.min(pages - 1));
    let counts: Vec<BTreeMap<usize, u64>> = (0..64).map(|r| seen(faces, r)).collect();
    let nearest = |set: &[usize; 16], page: usize| (0..16).min_by_key(|&i| (set[i] != page, apart(set[i], page))).unwrap_or(0);
    // What a region loses with a set: how often a page is seen, by how unlike its stand-in is.
    let loss = |set: &[usize; 16], count: &BTreeMap<usize, u64>| -> i64 {
        count.iter().map(|(&page, &n)| n as i64 * apart(set[nearest(set, page)], page)).sum()
    };
    let wanted = |count: &BTreeMap<usize, u64>| -> [usize; 16] {
        let mut set = base;
        let fixed: Vec<usize> = faces.jambs.iter().map(|j| j.0).collect();
        let mut missing: Vec<usize> = count.keys().copied().filter(|p| !set.contains(p)).collect();
        missing.sort_by_key(|p| std::cmp::Reverse(count[p]));
        // Each takes the place whose page is seen least from here.
        for page in missing {
            let place = (0..16).filter(|&i| !faces.jambs.iter().any(|j| j.1 == i) && !fixed.contains(&set[i])).min_by_key(|&i| count.get(&set[i]).copied().unwrap_or(0));
            if let Some(place) = place {
                if count.get(&set[place]).copied().unwrap_or(0) < count[&page] {
                    set[place] = page;
                }
            }
        }
        set
    };
    let mut sets = vec![base];
    let mut of_region = vec![0u8; 64];
    let mut order: Vec<usize> = (0..64).filter(|&r| !counts[r].is_empty()).collect();
    order.sort_by_key(|&r| std::cmp::Reverse(loss(&base, &counts[r])));
    for &r in &order {
        let own = wanted(&counts[r]);
        let (mut best, lost) = (0..sets.len()).map(|i| (i, loss(&sets[i], &counts[r]))).min_by_key(|x| x.1).unwrap_or((0, 0));
        if lost > loss(&own, &counts[r]) && sets.len() < SETS {
            sets.push(own);
            best = sets.len() - 1;
        }
        of_region[r] = best as u8;
    }
    // How much of what is seen shows its own page.
    let share = |set_of: &dyn Fn(usize) -> [usize; 16]| {
        let (mut right, mut all) = (0, 0);
        for r in 0..64 {
            let set = set_of(r);
            for (&page, &n) in &counts[r] {
                all += n;
                if set.contains(&page) {
                    right += n;
                }
            }
        }
        100.0 * right as f64 / all.max(1) as f64
    };
    println!(
        "wall pages right: {:.1}% of what is seen with one set, {:.2}% with {} sets by region",
        share(&|_| base),
        share(&|r| sets[usize::from(of_region[r])]),
        sets.len()
    );
    let slot = sets.iter().map(|set| (0..pages).map(|p| nearest(set, p) as u8).collect()).collect();
    Regions { of_region, sets, slot }
}
