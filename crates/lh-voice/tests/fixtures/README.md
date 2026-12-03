# Audio fixtures

«Привет» spoken by `say -v Milena` (macOS), 0.6 s:

```sh
say -v Milena -o privet.wav --file-format=WAVE --data-format=LEI16@16000 "Привет"
ffmpeg -i privet.wav -c:a libopus -b:a 16k privet.ogg    # Telegram voice notes
ffmpeg -i privet.wav -c:a libopus -b:a 16k privet.webm   # MediaRecorder (Chromium, Safari 18.4+)
ffmpeg -i privet.wav -c:a aac -b:a 32k privet.m4a        # MediaRecorder (WebKit audio/mp4)
```
