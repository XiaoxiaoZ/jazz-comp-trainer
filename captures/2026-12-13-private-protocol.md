# EasyPlay2 私有蓝牙协议（来自 hub.cubyfun.com 前端代码，2026-12-13）

来源：官方支持页 https://hub.cubyfun.com/ （标题 "EP2 Support — Cubyfun"）的打包脚本
`/assets/index-CIZ73wq2.js`。用 Web Bluetooth 连接名字以 `EP2-MIDI` 开头的设备。

- 服务 `fedcba98-7654-3210-f0de-bc9a78563412`
- 特征 `ddeeff12-3456-7890-8967-452301efcdab`（写用 writeWithResponse，收用 notify）

## 帧格式
| 偏移 | 内容 |
|---|---|
| 0 | `0x55` 帧头 |
| 1 | `0x01` 版本 |
| 2 | `0xA6` 帧类型 |
| 3 | 序号 seq（0–255 递增） |
| 4–7 | 帧长 L（小端 u32）= 14 + payload 长度（不含末尾 CRC） |
| 8 | 帧头 CRC = crc8(bytes[0..8]) |
| 9 | 方向：App→设备 `0x12`；设备→App 观察到 `0x21` |
| 10 | cmdType |
| 11 | cmd |
| 12 | packType：App 发请求 `3`（需应答）/ `2`；设备应答 `0` |
| 13 | `0x00` |
| 14.. | payload |
| L | 整帧 CRC = crc8(bytes[0..L]) |

crc8：初值 0，多项式 0x07，不反转（CRC-8/SMBUS）。已用抓到的包验证两个 CRC 都对。

## 官方页面用到的命令
| cmdType | cmd | 作用 |
|---|---|---|
| `0xB1` (177) | 1 | 读设备信息 → result, model, sn, firmwareVersion, battery, hwVersion, sku |
| `0xB3` (179) | 1 | **打开 OTA 热点（固件升级）——不要碰** |
| `0xB3` | 3 | 取消 OTA |
| `0xB3` | 18 | 同步时间（payload = u32 unix 秒） |
| `0xB3` | 2 / 4 / 7 | 设备事件：ready / complete / wifi 状态 |

结果码：0 成功，1–5 帧错误，6 参数错，7 不支持，8 忙，9 未就绪，10 内部错，11 超时，12 未找到，13 电量低。

## 我们抓到的设备上报
开关灯时：`cmdType 0xB4 (180), cmd 6, packType 2, payload 01 0F vv`，vv ∈ {00, 64}。
0xB4 不在官方页面代码里——推测是"设置变更"事件，`0F` 可能是灯光设置项。

## 结论
官方页面只做设备信息和固件升级，**没有任何逐键控灯的命令**。逐键控灯是否存在仍未知。
官方 FAQ：灯全灭时，"单按左旋钮唤出菜单，再单按第 5 个大键切换灯光开/关"。

## 实测：读设备信息（0xB1/1）
发送 `55 01 A6 01 0E 00 00 00 EC 12 B1 01 03 00 2C`，琴回 `cmdType 0xB1 cmd 1 packType 0`，两个 CRC 都对。
结果码 0，型号 EP2-MUSIC，固件 V_OVS_1.0.14，电量 100%，硬件 V1.6.0，SKU EM2606-OVERSEA-（序列号不记录）。
结论：写入通道可用，组帧和 CRC 正确。
