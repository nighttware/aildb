#!/bin/sh
# The recordings and the videos of tests/media, written again. The
# recordings: four seconds of one
# channel in which, after a second of silence, a tone of 300 Hz and
# one of 700 Hz are heard for half a second each, which the engine
# of speech of the tests hears as the words "lantern" and "signal"
# (src/transcribe/fake.rs), in each container and codec that is
# read, and in Opus, which is not. It needs ffmpeg with libmp3lame,
# libvorbis and libopus, which no test does: the files are kept. A
# file of Ogg has another number of its stream each time it is
# written, and so other bytes with the same sound.
#
#   tools/media-fixtures.sh
set -eu
cd "$(dirname "$0")/.."
out=tests/media
mkdir -p "$out"
sound="aevalsrc=0.5*sin(2*PI*300*t)*between(t\,1\,1.5)+0.5*sin(2*PI*700*t)*between(t\,1.5\,2):s=22050:d=4"
run() {
	ffmpeg -hide_banner -loglevel error -y -bitexact -f lavfi -i "$sound" -ac 1 -map_metadata -1 "$@"
}
run -c:a libmp3lame -b:a 32k "$out/words.mp3"
run -c:a flac "$out/words.flac"
run -c:a aac -b:a 32k "$out/words.m4a"
run -c:a libvorbis -q:a 0 "$out/words.ogg"
run -c:a libopus -b:a 16k "$out/opus.ogg"
# and in Matroska with FLAC, where the file says that its sound
# begins three hours into it, and 25 hours, which is not read
run -c:a flac -output_ts_offset 10800 "$out/late.mkv"
run -c:a flac -output_ts_offset 90000 "$out/day.mkv"

# The videos: six seconds of 64 by 48 points at ten frames a second,
# two seconds red, two green and two blue, with the sound above in
# those that have one. H.264 of the main profile, in which a frame
# is made of one that is shown after it, in MP4 and Matroska, and of
# the baseline profile and without a sound in QuickTime; VP9 in
# WebM; and VP8, which is not read. It needs libx264 and libvpx too.
shown="color=c=red:s=64x48:r=10:d=2[r];color=c=lime:s=64x48:r=10:d=2[g];color=c=blue:s=64x48:r=10:d=2[b];[r][g][b]concat=n=3:v=1:a=0[out0]"
film() {
	ffmpeg -hide_banner -loglevel error -y -bitexact -threads 1 -f lavfi -i "$shown" "$@"
}
heard="-f lavfi -i ${sound%:d=4}:d=6 -ac 1"
h264="-c:v libx264 -pix_fmt yuv420p -g 30 -x264-params threads=1"
# shellcheck disable=SC2086
film $heard $h264 -profile:v main -bf 2 -c:a aac -b:a 32k -movflags +faststart -map_metadata -1 "$out/scenes.mp4"
# shellcheck disable=SC2086
film $heard $h264 -profile:v main -bf 2 -c:a libvorbis -q:a 0 -map_metadata -1 "$out/scenes.mkv"
# shellcheck disable=SC2086
film $h264 -profile:v baseline -map_metadata -1 "$out/silent.mov"
# shellcheck disable=SC2086
film $heard -c:v libvpx-vp9 -pix_fmt yuv420p -b:v 0 -crf 40 -g 30 -c:a libvorbis -q:a 0 -map_metadata -1 "$out/scenes.webm"
film -t 1 -c:v libvpx -b:v 100k -map_metadata -1 "$out/vp8.webm"
# and VP9 with a sound of Opus: pictures that are read beside a
# sound that is not
# shellcheck disable=SC2086
film $heard -c:v libvpx-vp9 -pix_fmt yuv420p -b:v 0 -crf 40 -g 30 -c:a libopus -b:a 16k -map_metadata -1 "$out/unheard.webm"
# and a picture that stands still for 65 seconds, two frames a second
ffmpeg -hide_banner -loglevel error -y -bitexact -threads 1 -f lavfi -i "color=c=yellow:s=64x48:r=2:d=65" \
	-c:v libvpx-vp9 -pix_fmt yuv420p -b:v 0 -crf 40 -g 60 -map_metadata -1 "$out/still.webm"

# The videos that are shown turned: 64 by 48 points for a second,
# the corner at the top on the left red, on the right green, at the
# bottom on the left blue and on the right yellow. `corners.mp4` is
# stored as it is shown. The others are stored turned and say by
# how much they are to be turned back to be shown so: by a quarter
# with the clock, by a half, and by a quarter against it, which is
# in QuickTime. ffmpeg names the turn against the clock.
# They are silent H.264 with no frame made of one shown after it.
plain="-c:v libx264 -pix_fmt yuv420p -g 30 -bf 0 -x264-params threads=1 -map_metadata -1"
drawn() {
	graph=$1
	shift
	ffmpeg -hide_banner -loglevel error -y -bitexact -threads 1 -f lavfi -i "$graph" "$@"
}
corners="color=c=red:s=32x24:r=10:d=1[a];color=c=lime:s=32x24:r=10:d=1[b];color=c=blue:s=32x24:r=10:d=1[c];color=c=yellow:s=32x24:r=10:d=1[d];[a][b]hstack[t];[c][d]hstack[u];[t][u]vstack"
# shellcheck disable=SC2086
drawn "$corners[out0]" $plain "$out/corners.mp4"
turned() {
	stored=$1
	angle=$2
	to=$3
	# shellcheck disable=SC2086
	drawn "$corners,$stored[out0]" $plain "$out/turned.tmp.mp4"
	ffmpeg -hide_banner -loglevel error -y -bitexact -display_rotation "$angle" -i "$out/turned.tmp.mp4" -c copy -map_metadata -1 "$to"
	rm "$out/turned.tmp.mp4"
}
turned "transpose=cclock" -90 "$out/corners-90.mp4"
turned "hflip,vflip" 180 "$out/corners-180.mp4"
turned "transpose=clock" 90 "$out/corners-270.mov"
# and one that is to be shown as in a mirror, which is no turn
ffmpeg -hide_banner -loglevel error -y -bitexact -display_hflip -i "$out/corners.mp4" -c copy -map_metadata -1 "$out/corners-mirror.mp4"

# The videos of what changes within a shot. A square of 120 points on white,
# 320 by 240, red for three seconds and blue for three: the colours
# of the whole picture hardly change.
white="color=c=white:s=320x240:r=10:d=3"
box="x=100:y=60:w=120:h=120:t=fill"
# shellcheck disable=SC2086
drawn "$white,drawbox=$box:color=red[a];$white,drawbox=$box:color=blue[b];[a][b]concat=n=2:v=1:a=0[out0]" $plain "$out/square.mp4"
# 160 by 120 and eight seconds: a green square that is there from
# the fourth second to the fifth,
small="color=c=white:s=160x120:r=10:d=8"
# shellcheck disable=SC2086
drawn "$small,drawbox=x=20:y=20:w=40:h=40:t=fill:color=green:enable='between(t,4,4.95)'" $plain "$out/brief.mp4"
# the same square for seven tenths of a second, from 0.2, from 0.7
# and from 1.2 seconds: before a scene is as long as a window, in
# one frame of those that are looked at, the one at half a second,
# at a second and at a second and a half,
for from in 200 700 1200; do
	# shellcheck disable=SC2086
	drawn "$small,drawbox=x=20:y=20:w=40:h=40:t=fill:color=green:enable='between(t,$from/1000,($from+700)/1000)'" $plain "$out/passing-$from.mp4"
done
# and for the last seven tenths of 1.9 seconds, until the video
# ends,
# shellcheck disable=SC2086
drawn "color=c=white:s=160x120:r=10:d=1.9,drawbox=x=20:y=20:w=40:h=40:t=fill:color=green:enable='gte(t,1.2)'" $plain "$out/ending.mp4"
# that video with two seconds of black after it, a cut,
# shellcheck disable=SC2086
drawn "color=c=white:s=160x120:r=10:d=1.9,drawbox=x=20:y=20:w=40:h=40:t=fill:color=green:enable='gte(t,1.2)'[a];color=c=black:s=160x120:r=10:d=2[b];[a][b]concat=n=2:v=1:a=0[out0]" $plain "$out/before-cut.mp4"
# and of 320 by 240 points, the square a 48th of the picture, with
# which the colours of the whole picture are not far enough apart
# across the cut for it to be told by them: white and black have
# the same two planes of colour,
# shellcheck disable=SC2086
drawn "color=c=white:s=320x240:r=10:d=1.9,drawbox=x=20:y=20:w=40:h=40:t=fill:color=green:enable='gte(t,1.2)'[a];color=c=black:s=320x240:r=10:d=2[b];[a][b]concat=n=2:v=1:a=0[out0]" $plain "$out/before-black.mp4"
# a square that is on the left for four seconds and on the right
# for four, so that the picture has the same colours throughout,
# shellcheck disable=SC2086
drawn "$small,drawbox=x=10:y=40:w=40:h=40:t=fill:color=red:enable='lt(t,3.95)',drawbox=x=110:y=40:w=40:h=40:t=fill:color=red:enable='gte(t,3.95)'" $plain "$out/moved.mp4"
# a square that goes from black to white in ten seconds, with no
# cut,
# shellcheck disable=SC2086
drawn "color=c=white:s=160x120:r=10:d=10,geq=lum='if(between(X,40,119)*between(Y,20,99),16+T*20,235)':cb=128:cr=128" $plain "$out/fade.mp4"
# and one whose frames are not a fixed time apart: the square on
# the left for three seconds of ten frames, then on the right for
# six seconds of three frames each
left="color=c=white:s=160x120:r=10:d=3,drawbox=x=10:y=40:w=40:h=40:t=fill:color=red"
right="color=c=white:s=160x120:r=3:d=6,drawbox=x=110:y=40:w=40:h=40:t=fill:color=red"
# shellcheck disable=SC2086
drawn "$left[a];$right[b];[a][b]concat=n=2:v=1:a=0[out0]" -fps_mode vfr $plain "$out/uneven.mkv"
ls -l "$out"

# The files of example/eval-media/files, which `make eval-media`
# indexes with a model of images: 320 by 240 points, ten frames a
# second, drawings on white that a query names. The square that is
# red and then blue again, and beside it a video in which it is blue
# throughout and a picture of each colour;
media=example/eval-media/files
mkdir -p "$media"
cp "$out/square.mp4" "$media/two-colours.mp4"
# shellcheck disable=SC2086
drawn "color=c=white:s=320x240:r=10:d=6,drawbox=$box:color=blue" $plain "$media/blue.mp4"
drawn "color=c=white:s=320x240:r=10:d=1,drawbox=$box:color=red" -frames:v 1 "$media/red.png"
drawn "color=c=white:s=320x240:r=10:d=1,drawbox=$box:color=blue" -frames:v 1 "$media/blue.png"
# four drawings of two seconds each in one shot: a green circle, an
# orange triangle, a black cross and a brown bar;
page="color=c=white:s=320x240:r=10:d=8,format=gbrp"
circle="lt(hypot(X-160,Y-120),60)*lt(T,1.95)"
triangle="between(Y,50,190)*lte(abs(X-160),(Y-50)/2)*between(T,1.95,3.95)"
cross="(lt(abs(X-160),15)*lt(abs(Y-120),70)+lt(abs(Y-120),15)*lt(abs(X-160),70))*between(T,3.95,5.95)"
bar="lt(abs(X-160),100)*lt(abs(Y-120),20)*gt(T,5.95)"
# shellcheck disable=SC2086
drawn "$page,geq=r='if($circle,0,if($triangle,255,if($cross,0,if($bar,139,255))))':g='if($circle,160,if($triangle,140,if($cross,0,if($bar,69,255))))':b='if($circle,0,if($triangle,0,if($cross,0,if($bar,19,255))))'" $plain "$media/shapes.mp4"
# a cyan diamond that is there from the fourth second to the fifth
# of ten;
diamond="lt(abs(X-160)+abs(Y-120),70)*between(T,3.95,4.95)"
# shellcheck disable=SC2086
drawn "color=c=white:s=320x240:r=10:d=10,format=gbrp,geq=r='if($diamond,0,255)':g='if($diamond,200,255)':b='if($diamond,220,255)'" $plain "$media/brief.mp4"
# a blue circle that grows for ten seconds, a picture that changes
# throughout and shows one thing;
grows="lt(hypot(X-160,Y-120),10+T*10)"
# shellcheck disable=SC2086
drawn "color=c=white:s=320x240:r=10:d=10,format=gbrp,geq=r='if($grows,0,255)':g='if($grows,0,255)':b='if($grows,255,255)'" $plain "$media/grows.mp4"
# a word, stored on its side and shown upright; it needs a ffmpeg
# with drawtext, and the font is the one fontconfig gives for sans;
font=$(fc-match -f '%{file}' sans)
# shellcheck disable=SC2086
drawn "color=c=white:s=320x240:r=10:d=3,drawtext=fontfile=$font:text=HARBOUR:fontsize=56:fontcolor=black:x=(w-text_w)/2:y=(h-text_h)/2,transpose=cclock" $plain "$media/sideways.tmp.mp4"
ffmpeg -hide_banner -loglevel error -y -bitexact -display_rotation -90 -i "$media/sideways.tmp.mp4" -c copy -map_metadata -1 "$media/sideways.mp4"
rm "$media/sideways.tmp.mp4"
# and a picture that no video has: black and white stripes
drawn "color=c=white:s=320x240:r=10:d=1,geq=lum='if(mod(floor(X/20),2),16,235)':cb=128:cr=128" -frames:v 1 "$media/stripes.png"
ls -l "$media"
