#!/usr/bin/env python3
"""Makes the files the tests use, here: two seconds of 440 Hz in each format, with tags and
a cover; and films (needs ffmpeg). The sound and the picture are ffmpeg's own test signals."""
import os
import subprocess

os.chdir(os.path.dirname(os.path.abspath(__file__)))
TAGS = {"title": "Copper Morning", "artist": "Lena Hart", "album": "First Light", "track": "3", "date": "2024"}
TONE = ["-f", "lavfi", "-i", "sine=440:d=2:r=44100,volume=3,aformat=channel_layouts=stereo"]
COVER = ["-i", "cover.jpg", "-map", "0:a", "-map", "1:v", "-c:v", "copy", "-disposition:v", "attached_pic"]


def ffmpeg(*args):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], check=True)


ffmpeg("-f", "lavfi", "-i", "testsrc=s=96x96", "-frames:v", "1", "cover.jpg")
for name, args in {
    "tone.mp3": [*COVER, "-id3v2_version", "3", "-b:a", "64k"],
    "tone.m4a": [*COVER, "-c:a", "aac", "-b:a", "64k"],
    "tone.flac": COVER,
    "tone.ogg": ["-c:a", "libvorbis", "-q:a", "1"],
    "alac.m4a": [*COVER, "-c:a", "alac"],
}.items():
    ffmpeg(*TONE, *args, *(a for k, v in TAGS.items() for a in ("-metadata", f"{k}={v}")), name)
ffmpeg("-f", "lavfi", "-i", "color=red:s=8x6,format=rgb24", "-frames:v", "1", "red.png")
ffmpeg(*TONE, "-c:a", "aac", "-b:a", "64k", "tone.aac")
os.remove("cover.jpg")

# Four seconds of film: on the left, picture n of 120 has brightness 40 + n; on the right a
# white flash for a tenth of a second at each full second, together with a beep.
FLASH = "color=black:s=320x180:r=30:d=4,geq=lum='if(lt(X,160),40+N,if(lt(mod(N,30),3)*gte(N,30),235,16))':cb=128:cr='if(lt(X,160),90,128)'"
BEEP = "aevalsrc='0.4*sin(2*PI*1000*t)*lt(mod(t,1),0.1)*gte(t,1)':s=48000:d=4"
PLAIN = ["-map_metadata", "-1", "-fflags", "+bitexact", "-flags", "+bitexact"]
ffmpeg("-f", "lavfi", "-i", FLASH, "-f", "lavfi", "-i", BEEP, *PLAIN, "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-g", "60", "-bf", "3", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "64k", "clip.mp4")
ffmpeg("-i", "clip.mp4", *PLAIN, "-c", "copy", "clip.mkv")
ffmpeg("-display_rotation", "-90", "-i", "clip.mp4", *PLAIN, "-t", "1", "-c", "copy", "-an", "turned.mov")
ffmpeg("-i", "clip.mp4", *PLAIN, "-t", "2", "-c:v", "mjpeg", "-q:v", "4", "-pix_fmt", "yuvj420p", "-an", "clip.avi")
ffmpeg("-i", "clip.mp4", *PLAIN, "-t", "0.2", "-c:v", "mpeg4", "-an", "divx.mp4")
