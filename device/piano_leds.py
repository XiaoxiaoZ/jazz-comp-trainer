# piano_leds.py —— M5Stack Core（UIFlow 1.12 MicroPython）驱动钢琴上方的 WS2812 灯带。
#
# 装法：python tools/m5tool.py put piano_leds.py /flash/piano_leds.py（用 M5code 仓库里的工具）
# 启动：电脑端 `jazz-comp-trainer strip-test` 会自动 Ctrl-C 停掉桌宠、进 raw REPL、运行 main()。
#       M5 一重启就回到原来的桌宠（/flash/main.py 不动）。
#
# 串口协议（每行一条命令，ASCII，115200）：
#   C                     清空缓冲（全黑，不立即显示）
#   R <起点> <个数> <RRGGBB>  把一段灯写进缓冲
#   B <0-255>             全局亮度
#   S                     把缓冲显示出来（先按电流上限缩放）
#   ?                     回一行 "PIANO_LEDS <灯数> <亮度>"
#   Q                     熄灭并退出
# 电脑端只在 S 时整帧刷新，所以换和弦不会闪出半帧。

import sys
import neopixel
from machine import Pin

PIN = 17        # Port C 数据线（原来 RGB 单元用的那根）
NUM = 176       # 88 键 × 每键约 2 颗（144 灯/米）
MAX_MA = 2000   # 估算总电流上限（毫安），超过就整体调暗；电源用 5V 4A


def _show(np, buf, num, bright):
    total = 0
    for v in buf:
        total += v
    # 每个通道满亮约 20mA
    est = total * 20 * bright // (255 * 255)
    k = bright
    if est > MAX_MA:
        k = bright * MAX_MA // est
    for i in range(num):
        j = 3 * i
        np[i] = (buf[j] * k // 255, buf[j + 1] * k // 255, buf[j + 2] * k // 255)
    np.write()


def main(pin=PIN, num=NUM):
    np = neopixel.NeoPixel(Pin(pin, Pin.OUT), num)
    buf = bytearray(3 * num)
    bright = 64
    np.fill((0, 0, 0))
    np.write()
    print('PIANO_LEDS ready', num)
    while True:
        line = sys.stdin.readline()
        p = line.split()
        if not p:
            continue
        c = p[0]
        try:
            if c == 'C':
                for i in range(len(buf)):
                    buf[i] = 0
            elif c == 'R':
                s, n, v = int(p[1]), int(p[2]), int(p[3], 16)
                r, g, b = (v >> 16) & 255, (v >> 8) & 255, v & 255
                for i in range(max(0, s), min(num, s + n)):
                    buf[3 * i] = r
                    buf[3 * i + 1] = g
                    buf[3 * i + 2] = b
            elif c == 'B':
                bright = max(0, min(255, int(p[1])))
            elif c == 'S':
                _show(np, buf, num, bright)
            elif c == '?':
                print('PIANO_LEDS', num, bright)
            elif c == 'Q':
                np.fill((0, 0, 0))
                np.write()
                print('PIANO_LEDS bye')
                return
        except Exception as e:
            print('ERR', e)
