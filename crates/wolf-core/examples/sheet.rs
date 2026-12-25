//! Draws all pages of a data set on one numbered sheet, to look at: `sheet <data folder> sprites|walls|pictures <first> <last> <out.png>`.
use std::io::Write;
use wolf_core::palette::wolf3d_palette;
use wolf_core::vga::VgaGraph;
use wolf_core::vswap::{VSwap, VSwapOptions};

const CELL: usize = 72;
const ACROSS: usize = 16;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [folder, kind, first, last, out] = &words[..] else { panic!("sheet <folder> sprites|walls|pictures <first> <last> <out.png>") };
    let extension = std::fs::read_dir(folder).unwrap().flatten().find_map(|f| f.file_name().to_string_lossy().to_uppercase().strip_prefix("VSWAP.").map(str::to_owned)).unwrap();
    let file = |stem: &str| std::fs::read(format!("{folder}/{stem}.{extension}")).unwrap();
    let palette = wolf3d_palette();
    let vswap = VSwap::parse(&file("VSWAP"), VSwapOptions::default()).unwrap();
    let vga = (kind == "pictures").then(|| VgaGraph::parse(&file("VGAHEAD"), &file("VGADICT"), &file("VGAGRAPH")).unwrap());
    if let Some(vga) = &vga {
        println!("{} pictures, {} fonts, {:?}", vga.pictures.len(), vga.fonts.len(), vga.hud);
    }
    println!("sprites from page {}, sounds from page {}", vswap.sprite_page, vswap.sound_page);
    let (first, last): (usize, usize) = (first.parse().unwrap(), last.parse().unwrap());
    let rows = (last - first) / ACROSS + 1;
    let (width, height) = (ACROSS * CELL, rows * CELL);
    let mut sheet = vec![60u8; width * height * 3];
    for index in first..=last {
        let (left, top) = ((index - first) % ACROSS * CELL, (index - first) / ACROSS * CELL);
        let mut put = |x: usize, y: usize, colour: [u8; 4]| {
            if x < 70 && y < 70 && colour[3] > 0 {
                let at = ((top + y) * width + left + x) * 3;
                sheet[at..at + 3].copy_from_slice(&colour[..3]);
            }
        };
        if let Some(vga) = &vga {
            if let Some(p) = vga.picture(index) {
                let by = p.width.max(p.height).div_ceil(64);
                (0..p.height / by).for_each(|y| (0..p.width / by).for_each(|x| put(x, y, palette[usize::from(p.pixels[y * by * p.width + x * by])])));
            }
        } else if let Some(page) = vswap.page(index + if kind == "sprites" { vswap.sprite_page } else { 0 }) {
            page.rgba.chunks_exact(4).enumerate().for_each(|(i, c)| put(i % page.size, i / page.size, [c[0], c[1], c[2], c[3]]));
        }
    }
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for row in sheet.chunks_exact(width * 3) {
        packed.write_all(&[0]).unwrap();
        packed.write_all(row).unwrap();
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8], data: &[u8]| {
        png.extend((data.len() as u32).to_be_bytes());
        let body = [name, data].concat();
        let mut crc = flate2::Crc::new();
        crc.update(&body);
        png.extend(body);
        png.extend(crc.sum().to_be_bytes());
    };
    chunk(b"IHDR", &[&(width as u32).to_be_bytes()[..], &(height as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat());
    chunk(b"IDAT", &packed.finish().unwrap());
    chunk(b"IEND", &[]);
    std::fs::write(out, png).unwrap();
}
