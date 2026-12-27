# tools/h264enc

- `check.sh`: encodes desktop-like clips (`clips.py`) and compares ffmpeg's decoded pictures with the encoder's own, byte by byte. Also caps the bitrate of the cheap cases.
- `encode.fi`: raw BGRA in, `.h264` and `.yuv` out, one line of timing and size per picture.
