# 2026-12-13 Bluetooth listen-only capture (`cargo run -- ble-listen`)

English | [中文](2026-12-13-ble-listen.md)

Device: `EP2-MIDI-2AA2` (E0:50:0D:F7:2A:A3). Notifications were only subscribed to; nothing was written.

## GATT services
| Service | Characteristic | Properties |
|---|---|---|
| 1800 Generic Access | 2a00 / 2a01 / 2aa6 | READ |
| 1801 Generic Attribute | 2a05 | INDICATE (held by Windows, subscription refused) |
| 03b80e5a-… BLE-MIDI | 7772e5db-… | READ, WRITE, WRITE_NO_RSP, NOTIFY |
| **fedcba98-7654-3210-f0de-bc9a78563412 private** | **ddeeff12-3456-7890-8967-452301efcdab** | READ, WRITE, WRITE_NO_RSP, NOTIFY |

## BLE-MIDI channel
- User key presses: `90 nn 7F` / `80 nn 00`, i.e. **channel 1**, velocity 127 (channel 16 over USB)
- Many `9C nn 64` / `8C nn 40`: **channel 13**, velocity 100, notes 0x45/0x48/0x4A/0x53 cycling. Probably the keyboard's built-in rhythm/accompaniment playing by itself.
- Occasional `90 3F 7F`: ch1 D#4

## Private channel (4 packets, around 127–131 s, while the user was using the menu)
```
55 01 A6 35 11 00 00 00 80 21 B4 06 02 00 01 0F 00 6A
55 01 A6 38 11 00 00 00 74 21 B4 06 02 00 01 0F 64 51
55 01 A6 3A 11 00 00 00 B0 21 B4 06 02 00 01 0F 00 6A
55 01 A6 3D 11 00 00 00 99 21 B4 06 02 00 01 0F 64 51
```
First reading (guesses at the time; the full format is in [`2026-12-13-private-protocol.en.md`](2026-12-13-private-protocol.en.md)):
- `55` header; `01` direction (device→app?); `A6` command type; byte 4 is an incrementing sequence number
- `11` = 17 = number of bytes after the header
- Byte 9 differs in every packet (80/74/B0/99) and, like the sequence number, does not affect the last byte
- The value after `… 01 0F` toggles between `00` and `64` (0 / 100), like an on/off or percentage setting (the light switch?)
- The last byte changes with the value (00→6A, 64→51), like a checksum; algorithm not yet confirmed
