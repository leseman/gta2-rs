//! The `DELX` and `DELS` chunks: the deltas of the damaged places of a car.

/// The deltas of the sprites of a style file (`DELX` and `DELS`).
///
/// The engine loads the two sections of the style file
/// (`gtx_0x106C::load_delta_index_5AAD80` and
/// `gtx_0x106C::load_delta_store_5AADD0`):
///
/// * the `DELX` section is the index: every record names the sprite, the
///   number of its deltas and the length of the data of every delta;
/// * the `DELS` section holds the data of the deltas: every delta is a
///   series of runs, and every run is an offset, a length and the bytes
///   of the run.
///
/// A delta writes palette indices over the picture of a sprite.  The deltas
/// of the cars are the pictures of the damaged car: the dents, the broken
/// lights and the broken doors are drawn over the picture of the car
/// (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
/// `Source/sprite.cpp:355`).
#[derive(Debug, Clone, Default)]
pub struct DeltaStore {
    /// The deltas of every sprite that has deltas: the number of the
    /// sprite and its deltas.
    entries: Vec<(u16, Vec<SpriteDelta>)>,
}

/// The deltas of one sprite (`sprite_deltas`).
#[derive(Debug, Clone, Default)]
pub struct SpriteDelta {
    /// The runs of the delta (`delta_store_entry`).
    pub runs: Vec<DeltaRun>,
}

/// One run of a delta: the bytes that are written over the picture.
#[derive(Debug, Clone, Default)]
pub struct DeltaRun {
    /// The offset from the end of the previous run (`mOffset`).
    pub offset: u16,
    /// The number of bytes (`mLen`).
    pub len: u8,
    /// The bytes: the palette indices of the picture.
    pub data: Vec<u8>,
}

/// The stride of the pixel buffer of a sprite.
///
/// The engine stores the pixels of a sprite with a stride of 256 bytes
/// (`sprite_index::CopyPixels_5ABB00`, reG2 `Source/gtx_0x106C.cpp:1303`),
/// and the deltas of the style file use that layout.
pub const SPRITE_PAGE_STRIDE: usize = 256;

impl DeltaStore {
    /// Parse the `DELX` and the `DELS` sections of a style file.
    ///
    /// `gtx_0x106C::load_delta_index_5AAD80` reads the index and
    /// `gtx_0x106C::load_delta_store_5AADD0` reads the data; the rebuild
    /// reads both at once and keeps the data of every delta with it.
    pub fn parse(delx: &[u8], dels: &[u8]) -> DeltaStore {
        let mut entries = Vec::new();
        let mut store = 0usize;
        let mut off = 0usize;
        while off + 4 <= delx.len() {
            let sprite = u16::from_le_bytes([delx[off], delx[off + 1]]);
            let count = delx[off + 2] as usize;
            // The lengths of the deltas of the sprite.
            let mut lengths = Vec::with_capacity(count);
            for index in 0..count {
                let at = off + 4 + 2 * index;
                if at + 2 > delx.len() {
                    break;
                }
                lengths.push(u16::from_le_bytes([delx[at], delx[at + 1]]) as usize);
            }
            let mut deltas = Vec::with_capacity(lengths.len());
            for length in lengths {
                // The data of the delta: the runs until the length of the
                // delta is used up.
                let mut runs = Vec::new();
                let mut used = 0usize;
                while used < length {
                    if store + 3 > dels.len() {
                        break;
                    }
                    let offset = u16::from_le_bytes([dels[store], dels[store + 1]]);
                    let len = dels[store + 2] as usize;
                    if store + 3 + len > dels.len() {
                        break;
                    }
                    runs.push(DeltaRun {
                        offset,
                        len: len as u8,
                        data: dels[store + 3..store + 3 + len].to_vec(),
                    });
                    store += 3 + len;
                    used += 3 + len;
                }
                deltas.push(SpriteDelta { runs });
            }
            entries.push((sprite, deltas));
            off += 4 + 2 * count;
        }
        DeltaStore { entries }
    }

    /// The deltas of a sprite.
    pub fn deltas_of(&self, sprite: u16) -> Option<&[SpriteDelta]> {
        self.entries
            .iter()
            .find(|(index, _)| *index == sprite)
            .map(|(_, deltas)| deltas.as_slice())
    }

    /// The number of sprites that have deltas.
    pub fn sprite_count(&self) -> usize {
        self.entries.len()
    }
}

impl SpriteDelta {
    /// `sprite_delta::ApplyToPixels_5ABA00` (reG2
    /// `Source/gtx_0x106C.cpp:1175`).
    ///
    /// The runs are written over the picture: the offset of a run is the
    /// distance from the end of the previous run.
    pub fn apply(&self, buffer: &mut [u8]) {
        let mut pos = 0usize;
        for run in &self.runs {
            pos += run.offset as usize;
            let end = (pos + run.len as usize).min(buffer.len());
            if pos < end {
                buffer[pos..end].copy_from_slice(&run.data[..end - pos]);
            }
            pos += run.len as usize;
        }
    }

    /// `sprite_delta::ApplyMirroredToPixels_5ABA40` (reG2
    /// `Source/gtx_0x106C.cpp:1219`).
    ///
    /// The runs are written over the picture from right to left: the deltas
    /// of the other side of the car are the mirror images of the deltas of
    /// the first side.
    pub fn apply_mirrored(&self, buffer: &mut [u8], width: usize) {
        // The engine starts at the last pixel of the first row.
        let mut dst = width as i64 - 1;
        for run in &self.runs {
            let offset = run.offset as u32;
            let column = (offset & 0xFF) << 1;
            dst += offset as i64;
            dst -= column as i64;
            if column >= 0x100 {
                // The run wraps around the end of the row.
                dst += 0x200;
            }
            for byte in &run.data {
                if dst >= 0 && (dst as usize) < buffer.len() {
                    buffer[dst as usize] = *byte;
                }
                dst -= 1;
            }
        }
    }
}
