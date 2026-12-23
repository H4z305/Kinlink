# Kinlink voice notes: local transcriber setup

Kinlink turns a voice note you send to your own Kinlink bot into text **on this PC**. It never uses a cloud
speech service. If no local transcriber is found, the feature does nothing and tells you so; the audio is deleted
at once.

## What you need

1. [whisper.cpp](https://github.com/ggml-org/whisper.cpp), built or downloaded for Windows.
2. A multilingual speech model. For Arabic and English use a model whose name does **not** end in `.en`, for example
   `ggml-small.bin` (good balance) or `ggml-medium.bin` (slower, better with Arabic).
3. `ffmpeg` on your PATH. Telegram voice notes are OGG/Opus, and the server converts them with ffmpeg.

## Start the server

```powershell
whisper-server -m C:\models\ggml-small.bin --convert --port 8178
```

Leave it running. Kinlink looks for a whisper.cpp server on `127.0.0.1:8178` and `127.0.0.1:8080`, and checks that
its front page identifies itself as whisper.cpp before sending anything. If you use another port, enter the address
on the **Voice notes** page, for example `http://127.0.0.1:9000`. Only addresses on this PC are accepted
(`127.0.0.1`, `[::1]` or `localhost` with a port). Anything else is refused.

## How a voice note travels

1. You send a voice note (up to 2 minutes and 1 MB) to your Kinlink bot from your own Telegram account. Any other
   account, group or chat is ignored.
2. Kinlink downloads it, saves it in the profile's `voice` folder, and sends it to the local server only.
3. The audio file is deleted as soon as the text comes back. Turn on **Keep each voice note's audio** on the
   Voice notes page if you want it kept; it stays on this PC.
4. The text appears on the **Voice notes** page as a draft. You can fix it, pick a friend (Friend level or higher), and
   preview it. Nothing is sent until you press **Send**.
5. Your phone can show a Send button for the draft only while that same friend has a ping waiting for your reply.
   Otherwise sending needs the Kinlink window.

Only the text is sent. The audio never leaves this PC.
