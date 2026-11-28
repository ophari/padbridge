use core::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};

use crate::{XInputGamepad, XInputState, XInputVibration};

pub const SHARED_MEMORY_NAME: &str = "Local\\PadBridgeSharedMemory_v1";
pub const SHARED_MAGIC_BYTES: [u8; 8] = *b"PADBRG01";
pub const SHARED_VERSION: u32 = 1;
pub const SHARED_SLOT_COUNT: usize = 4;
pub const CAP_FLAG_FFB_SUPPORTED: u32 = 0x0001;
pub const HEARTBEAT_STALE_MS: u64 = 1000;

const MAGIC_LO: u32 = u32::from_le_bytes(*b"PADB");
const MAGIC_HI: u32 = u32::from_le_bytes(*b"RG01");

#[repr(C)]
pub struct SharedHeader {
    pub magic_lo: AtomicU32,
    pub magic_hi: AtomicU32,
    pub version: AtomicU32,
    pub slot_count: AtomicU32,
    pub mapper_pid: AtomicU32,
    pub mapper_enabled: AtomicU32,
    pub heartbeat_ms: AtomicU64,
    pub reserved: [u8; 32],
}

#[repr(C)]
pub struct SharedSlot {
    pub seq: AtomicU32,
    pub connected: AtomicU32,
    pub capabilities_flags: AtomicU32,
    pub packet_number: AtomicU32,
    pub gamepad_words: [AtomicU32; 3],
    pub pad0: u32,
    pub rumble_seq: AtomicU32,
    pub rumble_left: AtomicU32,
    pub rumble_right: AtomicU32,
    pub pad1: u32,
    pub proxy_heartbeat_ms: AtomicU64,
    pub reserved: [u8; 8],
}

#[repr(C)]
pub struct SharedMemoryLayout {
    pub header: SharedHeader,
    pub slots: [SharedSlot; SHARED_SLOT_COUNT],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotSnapshot {
    pub connected: bool,
    pub supports_ff: bool,
    pub state: XInputState,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct RumbleCommand {
    pub seq: u32,
    pub left: u16,
    pub right: u16,
}

impl SharedMemoryLayout {
    pub fn init_mapper(&self, pid: u32, now_ms: u64) {
        self.header.mapper_enabled.store(0, Ordering::Release);
        self.header.magic_lo.store(MAGIC_LO, Ordering::Relaxed);
        self.header.magic_hi.store(MAGIC_HI, Ordering::Relaxed);
        self.header.version.store(SHARED_VERSION, Ordering::Relaxed);
        self.header
            .slot_count
            .store(SHARED_SLOT_COUNT as u32, Ordering::Relaxed);
        self.header.mapper_pid.store(pid, Ordering::Relaxed);

        for slot in &self.slots {
            slot.seq.store(0, Ordering::Relaxed);
            slot.connected.store(0, Ordering::Relaxed);
            slot.capabilities_flags.store(0, Ordering::Relaxed);
            slot.packet_number.store(0, Ordering::Relaxed);
            for w in &slot.gamepad_words {
                w.store(0, Ordering::Relaxed);
            }
            slot.rumble_seq.store(0, Ordering::Relaxed);
            slot.rumble_left.store(0, Ordering::Relaxed);
            slot.rumble_right.store(0, Ordering::Relaxed);
            slot.proxy_heartbeat_ms.store(0, Ordering::Relaxed);
        }

        self.header.heartbeat_ms.store(now_ms, Ordering::Release);
        self.header.mapper_enabled.store(1, Ordering::Release);
    }

    pub fn stop_mapper(&self) {
        self.header.mapper_enabled.store(0, Ordering::Release);
        for slot in &self.slots {
            let cur = slot.seq.load(Ordering::Relaxed) & !1;
            slot.seq.store(cur.wrapping_add(1), Ordering::Release);
            slot.connected.store(0, Ordering::Relaxed);
            slot.capabilities_flags.store(0, Ordering::Relaxed);
            for w in &slot.gamepad_words {
                w.store(0, Ordering::Relaxed);
            }
            slot.seq.store(cur.wrapping_add(2), Ordering::Release);
        }
    }

    pub fn request_stop(&self) {
        self.header.mapper_enabled.store(0, Ordering::Release);
    }

    pub fn is_mapper_enabled(&self) -> bool {
        self.header.mapper_enabled.load(Ordering::Acquire) == 1
    }

    pub fn is_mapper_active(&self, now_ms: u64) -> bool {
        if self.header.magic_lo.load(Ordering::Acquire) != MAGIC_LO
            || self.header.magic_hi.load(Ordering::Acquire) != MAGIC_HI
            || self.header.version.load(Ordering::Acquire) != SHARED_VERSION
            || self.header.mapper_enabled.load(Ordering::Acquire) != 1
        {
            return false;
        }
        let hb = self.header.heartbeat_ms.load(Ordering::Acquire);
        now_ms.saturating_sub(hb) <= HEARTBEAT_STALE_MS
    }

    pub fn touch_heartbeat(&self, now_ms: u64) {
        self.header.heartbeat_ms.store(now_ms, Ordering::Release);
    }

    pub fn write_slot_state(
        &self,
        slot_idx: usize,
        connected: bool,
        supports_ff: bool,
        gamepad: XInputGamepad,
        now_ms: u64,
    ) -> u32 {
        let Some(slot) = self.slots.get(slot_idx) else {
            return 0;
        };

        let prev_connected = slot.connected.load(Ordering::Relaxed) != 0;
        let prev_packet = slot.packet_number.load(Ordering::Relaxed);
        let prev_words = [
            slot.gamepad_words[0].load(Ordering::Relaxed),
            slot.gamepad_words[1].load(Ordering::Relaxed),
            slot.gamepad_words[2].load(Ordering::Relaxed),
        ];
        let new_words = if connected {
            gamepad.to_u32_words()
        } else {
            [0; 3]
        };

        let next_packet = if connected && (!prev_connected || new_words != prev_words) {
            prev_packet.wrapping_add(1).max(1)
        } else {
            prev_packet
        };
        let caps = if connected && supports_ff {
            CAP_FLAG_FFB_SUPPORTED
        } else {
            0
        };

        let even = slot.seq.load(Ordering::Relaxed) & !1;
        slot.seq.store(even.wrapping_add(1), Ordering::Release);
        fence(Ordering::Release);

        slot.connected
            .store(u32::from(connected), Ordering::Relaxed);
        slot.capabilities_flags.store(caps, Ordering::Relaxed);
        slot.packet_number.store(next_packet, Ordering::Relaxed);
        slot.gamepad_words[0].store(new_words[0], Ordering::Relaxed);
        slot.gamepad_words[1].store(new_words[1], Ordering::Relaxed);
        slot.gamepad_words[2].store(new_words[2], Ordering::Relaxed);

        slot.seq.store(even.wrapping_add(2), Ordering::Release);
        self.header.heartbeat_ms.store(now_ms, Ordering::Release);
        next_packet
    }

    pub fn read_slot_state(&self, slot_idx: usize, now_ms: u64) -> SlotSnapshot {
        let Some(slot) = self.slots.get(slot_idx) else {
            return SlotSnapshot::default();
        };
        if !self.is_mapper_active(now_ms) {
            return SlotSnapshot::default();
        }

        let mut last = SlotSnapshot::default();
        for _ in 0..8 {
            let s1 = slot.seq.load(Ordering::Acquire);
            if (s1 & 1) != 0 {
                core::hint::spin_loop();
                continue;
            }

            let connected = slot.connected.load(Ordering::Relaxed) != 0;
            let supports_ff =
                (slot.capabilities_flags.load(Ordering::Relaxed) & CAP_FLAG_FFB_SUPPORTED) != 0;
            let packet = slot.packet_number.load(Ordering::Relaxed);
            let words = [
                slot.gamepad_words[0].load(Ordering::Relaxed),
                slot.gamepad_words[1].load(Ordering::Relaxed),
                slot.gamepad_words[2].load(Ordering::Relaxed),
            ];

            fence(Ordering::Acquire);
            let s2 = slot.seq.load(Ordering::Acquire);
            last = SlotSnapshot {
                connected,
                supports_ff,
                state: XInputState {
                    dw_packet_number: packet,
                    gamepad: XInputGamepad::from_u32_words(words),
                },
            };
            if s1 == s2 {
                return last;
            }
        }
        last
    }

    pub fn write_rumble(&self, slot_idx: usize, vibration: XInputVibration, now_ms: u64) {
        let Some(slot) = self.slots.get(slot_idx) else {
            return;
        };
        slot.rumble_left
            .store(vibration.w_left_motor_speed as u32, Ordering::Relaxed);
        slot.rumble_right
            .store(vibration.w_right_motor_speed as u32, Ordering::Relaxed);
        slot.proxy_heartbeat_ms.store(now_ms, Ordering::Release);
        slot.rumble_seq.fetch_add(1, Ordering::AcqRel);
    }

    pub fn read_rumble(&self, slot_idx: usize) -> RumbleCommand {
        let Some(slot) = self.slots.get(slot_idx) else {
            return RumbleCommand::default();
        };
        let seq = slot.rumble_seq.load(Ordering::Acquire);
        let left = slot.rumble_left.load(Ordering::Relaxed).min(65535) as u16;
        let right = slot.rumble_right.load(Ordering::Relaxed).min(65535) as u16;
        RumbleCommand { seq, left, right }
    }

    pub fn touch_proxy_heartbeat(&self, slot_idx: usize, now_ms: u64) {
        if let Some(slot) = self.slots.get(slot_idx) {
            slot.proxy_heartbeat_ms.store(now_ms, Ordering::Release);
        }
    }

    pub fn proxy_heartbeat_ms(&self, slot_idx: usize) -> u64 {
        self.slots
            .get(slot_idx)
            .map_or(0, |s| s.proxy_heartbeat_ms.load(Ordering::Acquire))
    }
}

#[cfg(test)]
mod tests {
    use core::mem::size_of;

    use super::*;
    use crate::XINPUT_GAMEPAD_A;

    fn zeroed_layout() -> SharedMemoryLayout {
        // Safe zero-initialized construction using const-like defaults.
        SharedMemoryLayout {
            header: SharedHeader {
                magic_lo: AtomicU32::new(0),
                magic_hi: AtomicU32::new(0),
                version: AtomicU32::new(0),
                slot_count: AtomicU32::new(0),
                mapper_pid: AtomicU32::new(0),
                mapper_enabled: AtomicU32::new(0),
                heartbeat_ms: AtomicU64::new(0),
                reserved: [0; 32],
            },
            slots: [
                SharedSlot::zeroed(),
                SharedSlot::zeroed(),
                SharedSlot::zeroed(),
                SharedSlot::zeroed(),
            ],
        }
    }

    impl SharedSlot {
        const fn zeroed() -> Self {
            Self {
                seq: AtomicU32::new(0),
                connected: AtomicU32::new(0),
                capabilities_flags: AtomicU32::new(0),
                packet_number: AtomicU32::new(0),
                gamepad_words: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
                pad0: 0,
                rumble_seq: AtomicU32::new(0),
                rumble_left: AtomicU32::new(0),
                rumble_right: AtomicU32::new(0),
                pad1: 0,
                proxy_heartbeat_ms: AtomicU64::new(0),
                reserved: [0; 8],
            }
        }
    }

    #[test]
    fn shared_memory_layout_sizes_match_frozen_spec() {
        assert_eq!(size_of::<SharedHeader>(), 64);
        assert_eq!(size_of::<SharedSlot>(), 64);
        assert_eq!(size_of::<SharedMemoryLayout>(), 320);
    }

    #[test]
    fn gamepad_word_pack_unpack_round_trip() {
        let gp = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A | 0x0100,
            b_left_trigger: 255,
            b_right_trigger: 127,
            s_thumb_lx: -32768,
            s_thumb_ly: 32767,
            s_thumb_rx: -1234,
            s_thumb_ry: 4321,
        };
        let words = gp.to_u32_words();
        assert_eq!(XInputGamepad::from_u32_words(words), gp);
    }

    #[test]
    fn seqlock_packet_number_and_stale_heartbeat_behave_as_spec() {
        let shm = zeroed_layout();
        shm.init_mapper(1234, 5000);
        assert!(shm.is_mapper_active(5500));
        assert!(!shm.is_mapper_active(5000 + HEARTBEAT_STALE_MS + 1));

        let gp1 = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A,
            b_left_trigger: 100,
            b_right_trigger: 0,
            s_thumb_lx: 15000,
            s_thumb_ly: -15000,
            s_thumb_rx: 0,
            s_thumb_ry: 0,
        };
        let p1 = shm.write_slot_state(0, true, true, gp1, 5100);
        assert_eq!(p1, 1);

        // Identical state does not bump packet number (FR-XI-1).
        let p2 = shm.write_slot_state(0, true, true, gp1, 5110);
        assert_eq!(p2, 1);

        let snap = shm.read_slot_state(0, 5200);
        assert!(snap.connected);
        assert!(snap.supports_ff);
        assert_eq!(snap.state.dw_packet_number, 1);
        assert_eq!(snap.state.gamepad, gp1);

        // Disconnect clears slot
        shm.write_slot_state(0, false, false, XInputGamepad::default(), 5300);
        let disconnected = shm.read_slot_state(0, 5350);
        assert!(!disconnected.connected);
    }

    #[test]
    fn rumble_channel_updates_seq_and_motor_speeds() {
        let shm = zeroed_layout();
        shm.init_mapper(10, 100);
        assert_eq!(shm.read_rumble(1).seq, 0);

        shm.write_rumble(
            1,
            XInputVibration {
                w_left_motor_speed: 40_000,
                w_right_motor_speed: 12_345,
            },
            150,
        );
        let cmd = shm.read_rumble(1);
        assert_eq!(cmd.seq, 1);
        assert_eq!(cmd.left, 40_000);
        assert_eq!(cmd.right, 12_345);
        assert_eq!(shm.proxy_heartbeat_ms(1), 150);
    }
}
