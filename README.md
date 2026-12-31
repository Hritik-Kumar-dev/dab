# dab

Quick video and audio jobs in a terminal app, a desktop window or one command.
It runs [smear](https://github.com/alecharmon/smear) and FFmpeg, using whichever is faster for the job.

## Install

Needs [Rust](https://rustup.rs) and FFmpeg.

| System | FFmpeg | Install dab |
| --- | --- | --- |
| Linux | `sudo apt install ffmpeg` | `./install.sh` |
| macOS | `brew install ffmpeg` | `./install.sh` (adds dab to `~/Applications`) |
| Windows | `winget install ffmpeg` | `.\install.ps1` in PowerShell (adds dab to the Start menu) |

smear is optional, for Linux and Apple silicon Macs; its own README has the install steps.
Without it, and on Windows, everything runs on FFmpeg. The speed comparison behind the engine choice was measured on Linux.

## Use

    dab                       # terminal app (drop a file onto the terminal)
    dab gui                   # desktop window (also in the app menu)
    dab audio talk.mp4
    dab trim talk.mp4 --start 1:30 --end 2:00
    dab compress talk.mp4 --height 720 --quality small

Results are saved next to the input. Nothing is overwritten.

## Which engine runs

| Job | Engine |
| --- | --- |
| compress, gif, mp3 | FFmpeg |
| trim, audio, wav, convert, thumb | smear (hands over to FFmpeg when it can't) |

Set `DAB_SMEAR` or `DAB_FFMPEG` to use a particular binary.

## License

MIT or Apache-2.0.

This repository previously held `ffkit`; it is still in the git history (commit fbf9e88).
