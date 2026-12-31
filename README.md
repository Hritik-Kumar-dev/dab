# dab

Quick video and audio jobs in a terminal app, a desktop window or one command.
It runs [smear](https://github.com/alecharmon/smear) and FFmpeg, using whichever is faster for the job.

## Install

Needs Linux, `ffmpeg` and Rust. smear is optional (without it everything runs on FFmpeg);
its own install steps are in its README.

    ./install.sh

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
