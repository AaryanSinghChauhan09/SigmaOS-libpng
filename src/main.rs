#![forbid(unsafe_code)]
//! sigmaos-libpng CLI — inspect a PNG file.
//!
//! Parses the PNG signature and chunk structure of a real file, extracts
//! IHDR metadata into the crate's `PngImage` model, registers it with a
//! `LibpngManager`, and prints a summary.

use libpng::{ChunkType, ColorType, LibpngManager, PngChunk, PngImage};
use std::env;
use std::fs;
use std::path::Path;

const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn chunk_type(tag: &[u8]) -> ChunkType {
    match tag {
        b"IHDR" => ChunkType::IHDR,
        b"PLTE" => ChunkType::PLTE,
        b"IDAT" => ChunkType::IDAT,
        b"IEND" => ChunkType::IEND,
        b"tEXt" => ChunkType::TExt,
        b"zTXt" => ChunkType::ZTxt,
        b"iTXt" => ChunkType::ITxt,
        _ => ChunkType::Other,
    }
}

fn color_type(v: u8) -> ColorType {
    match v {
        0 => ColorType::Grayscale,
        2 => ColorType::RGB,
        3 => ColorType::Palette,
        4 => ColorType::GrayscaleAlpha,
        6 => ColorType::RGBA,
        _ => ColorType::RGBA, // unknown; keep model total
    }
}

fn be_u32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn parse_png(path: &Path, data: &[u8]) -> Result<PngImage, String> {
    if data.len() < 8 || data[..8] != PNG_SIG {
        return Err(format!("{}: not a PNG file", path.display()));
    }
    let mut pos = 8usize;
    let mut chunks = Vec::new();
    let mut image: Option<PngImage> = None;

    while pos + 12 <= data.len() {
        let len = be_u32(&data[pos..pos + 4]) as usize;
        let tag = &data[pos + 4..pos + 8];
        let end = pos + 8 + len + 4;
        if end > data.len() {
            return Err(format!("{}: truncated chunk", path.display()));
        }
        let chunk_data = data[pos + 8..pos + 8 + len].to_vec();
        let crc = be_u32(&data[pos + 8 + len..end]);
        let ct = chunk_type(tag);

        if ct == ChunkType::IHDR {
            if len != 13 {
                return Err(format!("{}: bad IHDR length {len}", path.display()));
            }
            let d = &chunk_data;
            image = Some(PngImage {
                id: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                width: be_u32(&d[0..4]),
                height: be_u32(&d[4..8]),
                bit_depth: d[8],
                color_type: color_type(d[9]),
                interlaced: d[12] != 0,
                chunks: Vec::new(),
                data: Vec::new(),
            });
        }
        chunks.push(PngChunk {
            chunk_type: ct,
            data: chunk_data,
            crc,
        });
        if ct == ChunkType::IEND {
            break;
        }
        pos = end;
    }

    let mut img = image.ok_or_else(|| format!("{}: no IHDR chunk", path.display()))?;
    img.chunks = chunks;
    img.data = data.to_vec();
    Ok(img)
}

fn main() {
    let path = env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: sigmaos-libpng <file.png>");
        std::process::exit(2);
    });
    let path = Path::new(&path);
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("sigmaos-libpng: {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    let image = match parse_png(path, &data) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("sigmaos-libpng: {e}");
            std::process::exit(1);
        }
    };

    let mut mgr = LibpngManager::new("sigmaos-libpng");
    let id = image.id.clone();
    if let Err(e) = mgr.add_image(image.clone()) {
        eprintln!("sigmaos-libpng: register failed: {e}");
        std::process::exit(1);
    }

    println!(
        "{}: {}x{} bit_depth={} color={:?} interlaced={} chunks={} bytes={}",
        id,
        image.width,
        image.height,
        image.bit_depth,
        image.color_type,
        image.interlaced,
        image.chunks.len(),
        data.len()
    );
    let _ = mgr.get_image(&id);
}
