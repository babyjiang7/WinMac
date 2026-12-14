use std::io::{Read, Write};
use winmac_shader::emit::StaticSampler;
use winmac_shader::emit::root::{
    Param, ParamKind, RootLayout, RootSampler, Visibility, with_root_signature,
};

fn main() -> Result<(), String> {
    let mut cache = Vec::new();
    std::io::stdin()
        .take(281474)
        .read_to_end(&mut cache)
        .map_err(|err| err.to_string())?;
    let end = 281180;
    if cache.len() != 281473
        || &cache[..8] != b"VSH2\x07\0\0\0"
        || u32::from_le_bytes(cache[8..12].try_into().unwrap()) as usize != end - 12
    {
        return Err("Unexpected VSH2 header".into());
    }
    let mut root = RootLayout {
        params: vec![
            Param {
                kind: ParamKind::Constants { dwords: 8 },
                register: 0,
                space: 0,
                visibility: Visibility::All,
            },
            Param {
                kind: ParamKind::Srv,
                register: 255,
                space: 1,
                visibility: Visibility::All,
            },
        ],
        samplers: vec![],
        flags: RootLayout::flags_for(true),
    };
    let bytes = cache
        .get(end + 108..end + 268)
        .ok_or("Missing static samplers")?;
    for (index, entry) in bytes.chunks_exact(40).enumerate() {
        let words: [u32; 10] = std::array::from_fn(|slot| {
            u32::from_le_bytes(entry[slot * 4..slot * 4 + 4].try_into().unwrap())
        });
        let sampler = StaticSampler {
            filter: words[0],
            address: [words[1], words[2], words[3]],
            mip_lod_bias: f32::from_bits(words[4]),
            max_anisotropy: words[5],
            comparison: words[6],
            border: words[7],
            min_lod: f32::from_bits(words[8]),
            max_lod: f32::from_bits(words[9]),
        };
        root.samplers.push(RootSampler {
            sampler,
            filter: sampler.filter_for_host(true),
            register: index as u32,
            space: 0,
            visibility: Visibility::All,
        });
    }
    let program = with_root_signature(&cache[12..end], &root.serialize())?;
    let hash = program.iter().fold(1469598103934665603u64, |value, byte| {
        (value ^ u64::from(*byte)).wrapping_mul(1099511628211)
    });
    if hash != 0x62263841688637ba {
        return Err(format!("Unexpected HairOnly DXIL fingerprint {hash:016x}"));
    }
    let program = match std::env::args().nth(1).as_deref() {
        Some("original") => program,
        Some("uniform") => uniform_tiles(&program)?,
        _ => return Err("Expected original or uniform".into()),
    };
    std::io::stdout()
        .write_all(&program)
        .map_err(|err| err.to_string())
}

use winmac_shader::emit::sign_container;

fn bits(output: &mut Vec<u8>, value: usize, width: usize) {
    output.extend((0..width).map(|bit| ((value >> bit) & 1) as u8));
}

fn record<const COUNT: usize>(output: &mut Vec<u8>, code: usize, operands: [usize; COUNT]) {
    bits(output, 3, 4);
    for mut value in [code, COUNT].into_iter().chain(operands) {
        while value >= 32 {
            bits(output, value | 32, 6);
            value >>= 5;
        }
        bits(output, value, 6);
    }
}

fn copy_i32(output: &mut Vec<u8>, dest: usize, source: usize) {
    record(output, 2, [dest - source, dest - source, 11]);
}

fn uniform_tiles(program: &[u8]) -> Result<Vec<u8>, String> {
    if program.len() != 281460
        || &program[360..364] != b"DXIL"
        || &program[281172..281176] != b"RTS0"
    {
        return Err("Unexpected HairOnly container layout".into());
    }
    let source: Vec<u8> = program[..281172]
        .iter()
        .flat_map(|byte| (0..8).map(move |shift| (byte >> shift) & 1))
        .collect();
    let mut result = source[..56448].to_vec();
    record(&mut result, 1, [403]);
    result.extend_from_slice(&source[56476..58738]);
    for dest in 40..51 {
        copy_i32(&mut result, dest, 38);
    }
    record(&mut result, 28, [51 - 38, 401, 32]);
    result.extend_from_slice(&source[59602..78384]);
    record(&mut result, 11, [401, 1, 297]);
    result.extend_from_slice(&source[78430..78694]);
    for dest in 355..=416 {
        copy_i32(&mut result, dest, if dest == 404 { 354 } else { 351 });
    }
    result.extend_from_slice(&source[82594..83000]);
    for dest in 424..465 {
        copy_i32(&mut result, dest, 423);
    }
    record(&mut result, 28, [465 - 454, 790 + (465 - 455), 32]);
    result.extend_from_slice(&source[85756..2249318]);
    result.resize(result.len().next_multiple_of(32) + 32, 0);
    let mut updated: Vec<u8> = result
        .chunks_exact(8)
        .map(|byte| {
            byte.iter()
                .enumerate()
                .fold(0, |value, (bit, next)| value | next << bit)
        })
        .collect();
    updated.extend_from_slice(&program[281172..]);
    let removed = (program.len() - updated.len()) as u32;
    for (offset, delta) in [
        (24, removed),
        (56, removed),
        (364, removed),
        (372, removed / 4),
        (388, removed),
        (400, removed / 4),
        (7052, removed / 4),
    ] {
        let previous = u32::from_le_bytes(program[offset..offset + 4].try_into().unwrap());
        updated[offset..offset + 4].copy_from_slice(&(previous - delta).to_le_bytes());
    }
    updated[4..20].fill(0);
    updated[344..360].fill(0);
    sign_container(&mut updated)?;
    Ok(updated)
}
