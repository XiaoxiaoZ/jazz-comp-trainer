# EasyPlay 2 private Bluetooth protocol (from the hub.cubyfun.com front-end code, 2026-12-13)

English | [中文](2026-12-13-private-protocol.md)

Source: the bundled script `/assets/index-CIZ73wq2.js` of the official support page https://hub.cubyfun.com/ (title "EP2 Support — Cubyfun"). It uses Web Bluetooth to connect to devices whose name starts with `EP2-MIDI`.

- Service `fedcba98-7654-3210-f0de-bc9a78563412`
- Characteristic `ddeeff12-3456-7890-8967-452301efcdab` (writes use writeWithResponse, replies arrive as notifications)

## Frame format
| Offset | Content |
|---|---|
| 0 | `0x55` header |
| 1 | `0x01` version |
| 2 | `0xA6` frame type |
| 3 | sequence number (0–255, incrementing) |
| 4–7 | frame length L (little-endian u32) = 14 + payload length (excluding the trailing CRC) |
| 8 | header CRC = crc8(bytes[0..8]) |
| 9 | direction: app→device `0x12`; device→app observed as `0x21` |
| 10 | cmdType |
| 11 | cmd |
| 12 | packType: app request `3` (reply required) / `2`; device reply `0` |
| 13 | `0x00` |
| 14.. | payload |
| L | frame CRC = crc8(bytes[0..L]) |

crc8: initial value 0, polynomial 0x07, no reflection (CRC-8/SMBUS). Both CRCs were verified against captured packets.

## Commands used by the official page
| cmdType | cmd | Purpose |
|---|---|---|
| `0xB1` (177) | 1 | read device info → result, model, sn, firmwareVersion, battery, hwVersion, sku |
| `0xB3` (179) | 1 | **open the OTA hotspot (firmware update) — do not touch** |
| `0xB3` | 3 | cancel OTA |
| `0xB3` | 18 | sync time (payload = u32 unix seconds) |
| `0xB3` | 2 / 4 / 7 | device events: ready / complete / Wi-Fi status |

Result codes: 0 success, 1–5 frame errors, 6 bad parameter, 7 unsupported, 8 busy, 9 not ready, 10 internal error, 11 timeout, 12 not found, 13 low battery.

## Device reports we captured
When the light is switched on or off: `cmdType 0xB4 (180), cmd 6, packType 2, payload 01 0F vv`, vv ∈ {00, 64}.
0xB4 does not appear in the official page's code. It is probably a "setting changed" event, and `0F` may be the light setting.

## Conclusion
The official page only handles device info and firmware updates; **it has no command for lighting individual keys**. Whether such a command exists is still unknown.
Official FAQ: if all lights are off, "press the left knob once to open the menu, then press the 5th large key to toggle the lights".

## Test: read device info (0xB1/1)
Sent `55 01 A6 01 0E 00 00 00 EC 12 B1 01 03 00 2C`; the keyboard replied `cmdType 0xB1 cmd 1 packType 0`, both CRCs correct.
Result code 0, model EP2-MUSIC, firmware V_OVS_1.0.14, battery 100%, hardware V1.6.0, SKU EM2606-OVERSEA- (serial number not recorded).
Conclusion: the write channel works, and our framing and CRC are correct.

## Probing 0xB4/6 (only setting 0x0F, only values 00/64)
| Payload sent | Result code |
|---|---|
| `01 0F 00` (copy of the keyboard's light-off report) | 6 bad parameter |
| `01 0F 64` (copy of the light-on report) | 6 bad parameter |
| `0F 00` | 7 unsupported |
| `00 0F 00` | **no reply** |
| `02 0F 00` | 6 bad parameter |
| `01 0F` | 6 bad parameter |
| `02 0F` | 6 bad parameter |

Inference: 0xB4/6 is a command the keyboard knows. The first payload byte looks like a subcommand: 01 and 02 exist (with wrong parameters), 0x0F does not, 00 is unclear.
Copying the report format does not work as a setter. The light state never changed (every request was rejected).

## Firmware updated to V_OVS_1.0.16 (by the user, through the official OTA page)
Device info after the update: firmware V_OVS_1.0.16, hardware V1.6.0, battery 100%; the private protocol still replies.
Note: the 0xB4 probes above and the USB light tests were done on 1.0.14.
The 7 variants of 0xB4/6 were rerun on 1.0.16: result codes identical to 1.0.14 (`00 0F 00` still gets no reply). After the update the keys play and light normally (confirmed by the user).
