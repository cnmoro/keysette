"""Optional rebuild of assets/keys.ima with Python 3 and ffmpeg.

Run from the project root. See assets/CREDITS.md for source and license details.
The binary reads the checked-in pack and never downloads anything.
"""
import array
import math
from pathlib import Path
import struct
import subprocess
import sys
from urllib.parse import quote
from urllib.request import urlretrieve

VCSL = "sgossner/VCSL/c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e/"
EP = "sfzinstruments/jlearman.jRhodes3d/4508215a0ec6613a2af19d6f4dc7b329e0e7bba0/jRhodes3d-mono/"
KIT = "backmeupplz/drumkit-kits/04c2ad754456ce48c75b01e8a508ed73a2ec082c/virtuosity-jazz/"
SOURCES = [
    ("p48", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_C3_vl2_rr1.wav"),
    ("p52", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_E3_vl2_rr1.wav"),
    ("p56", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_G#3_vl2_rr1.wav"),
    ("p60", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_C4_vl2_rr1.wav"),
    ("p64", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_E4_vl2_rr1.wav"),
    ("p68", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_G#4_vl2_rr1.wav"),
    ("p72", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_C5_vl2_rr1.wav"),
    ("p76", "{VCSL}Chordophones/Zithers/Grand Piano, Steinway B/NoSus/JHPiano_NoSus_Close_E5_vl2_rr1.wav"),
    ("e50", "{EP}A_050__D3_2.flac"),
    ("e55", "{EP}A_055__G3_2.flac"),
    ("e59", "{EP}A_059__B3_2.flac"),
    ("e62", "{EP}A_062__D4_2.flac"),
    ("e65", "{EP}A_065__F4_2.flac"),
    ("e71", "{EP}A_071__B4_2.flac"),
    ("e76", "{EP}A_076__E5_2.flac"),
    ("h59", "{VCSL}Chordophones/Composite Chordophones/Concert Harp/KSHarp_B3_mf1.wav"),
    ("h65", "{VCSL}Chordophones/Composite Chordophones/Concert Harp/KSHarp_F4_mf1.wav"),
    ("h69", "{VCSL}Chordophones/Composite Chordophones/Concert Harp/KSHarp_A4_mf1.wav"),
    ("h72", "{VCSL}Chordophones/Composite Chordophones/Concert Harp/KSHarp_C5_mf1.wav"),
    ("h76", "{VCSL}Chordophones/Composite Chordophones/Concert Harp/KSHarp_E5_mf1.wav"),
    ("d0", "{KIT}36_v3_rr1.wav"),
    ("d1", "{KIT}35_v2_rr4.wav"),
    ("d2", "{KIT}38_v16.wav"),
    ("d3", "{KIT}38_v27.wav"),
    ("d4", "{KIT}37_v4.wav"),
    ("d5", "{KIT}37_v7.wav"),
    ("d6", "{KIT}42_v2_rr1.wav"),
    ("d7", "{KIT}42_v3_rr2.wav"),
    ("d8", "{KIT}44_v2_rr1.wav"),
    ("d9", "{KIT}46_v2_rr3.wav"),
    ("d10", "{KIT}51_v1_rr3.wav"),
    ("d11", "{KIT}51_v2_rr2.wav"),
]
STEPS = [7,8,9,10,11,12,13,14,16,17,19,21,23,25,28,31,34,37,41,45,50,55,60,
         66,73,80,88,97,107,118,130,143,157,173,190,209,230,253,279,307,337,
         371,408,449,494,544,598,658,724,796,876,963,1060,1166,1282,1411,
         1552,1707,1878,2066,2272,2499,2749,3024,3327,3660,4026,4428,
         4871,5358,5894,6484,7132,7845,8630,9493,10442,11487,12635,13899,
         15289,16818,18500,20350,22385,24623,27086,29794,32767]


def encode(pcm):
    pred, idx = 0, 0
    result = bytearray()
    for i, sample in enumerate(pcm):
        step = STEPS[idx]
        error = round(sample*32767) - pred
        code = min(7, 4*abs(error)//step)
        delta = (step >> 3) + (step if code & 4 else 0) + (step >> 1 if code & 2 else 0) + (step >> 2 if code & 1 else 0)
        pred = max(-32768, min(32767, pred + (-delta if error < 0 else delta)))
        idx = max(0, min(88, idx + [-1,-1,-1,-1,2,4,6,8][code]))
        code |= 8 if error < 0 else 0
        if i % 2:
            result[-1] |= code << 4
        else:
            result.append(code)
    return result


def prepare(name, source, cache):
    path = cache / (name + Path(source).suffix)
    if not path.exists():
        urlretrieve("https://raw.githubusercontent.com/" + quote(source), path)
    drums = name.startswith("d")
    rate = 24000 if drums else 18000
    data = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(path),
                                   "-t", "4", "-ac", "1", "-ar", str(rate),
                                   "-f", "f32le", "-"])
    pcm = array.array("f", data)
    if sys.byteorder == "big":
        pcm.byteswap()
    peak = max(map(abs, pcm))
    onset = next(i for i,x in enumerate(pcm) if abs(x) > 0.04*peak)
    start = max(0, onset - int(rate*0.003))
    length = [0.58,0.55,0.55,0.62,0.4,0.45,0.25,0.28,0.4,0.8,1.2,1.35][int(name[1:])] if drums else (2.25 if name[0]=="h" else 2.95)
    pcm = pcm[start:start+int(length*rate)]
    phrase = pcm[:rate//3]
    rms = math.sqrt(sum(x*x for x in phrase)/len(phrase))
    gain = min(0.95 / peak, (0.22 if not drums else 1.)/rms)
    fade = rate*(0.06 if drums else 0.38)
    samples = [x*gain*min(1.,(len(pcm)-1-i)/fade) for i,x in enumerate(pcm)]
    pack = encode(samples)
    root = 0 if drums else int(name[1:])
    print(name, len(pack), round(rms*gain,3))
    return struct.pack("<BHI", root, rate, len(pack)) + pack


if __name__ == "__main__":
    cache = Path(sys.argv[1] if len(sys.argv)>1 else "target/source-notes")
    cache.mkdir(parents=True, exist_ok=True)
    bank = b"".join(prepare(n, path.format(VCSL=VCSL,EP=EP,KIT=KIT), cache) for n,path in SOURCES)
    Path("assets/keys.ima").write_bytes(bank)
