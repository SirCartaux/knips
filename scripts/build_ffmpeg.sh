#!/bin/zsh
# Baut das kleine, statisch gebundene ffmpeg für die Videokompression nach vendor/ffmpeg.
# Aufruf: build_ffmpeg.sh <entpackte ffmpeg-Quellen> <Präfix mit statischem SVT-AV1>
# x265 kommt als statische Bibliothek aus Homebrew (brew install x265).
set -e
F=${1:A}; S=${2:A}; OUT=${0:A:h}/../vendor; mkdir -p $OUT; OUT=${OUT:A}
P=$S/pc; mkdir -p $P; cp $S/lib/pkgconfig/SvtAv1Enc.pc $P/
X=$(brew --prefix x265); mkdir -p $S/x265; cp $X/lib/libx265.a $S/x265/libx265.a
sed -e "s|^libdir=.*|libdir=$S/x265|" -e 's|^Libs:.*|Libs: -L${libdir} -lx265 -lc++|' $X/lib/pkgconfig/x265.pc > $P/x265.pc
cd $F
PKG_CONFIG_LIBDIR=$P PKG_CONFIG_PATH= ./configure --cc=clang --enable-gpl --disable-everything --disable-autodetect --disable-doc --disable-debug --disable-network \
  --disable-ffplay --disable-avdevice --enable-videotoolbox --enable-audiotoolbox --enable-libx265 --enable-libsvtav1 \
  --pkg-config-flags=--static --enable-protocol=file,pipe --enable-demuxer=mov,concat,wav --enable-muxer=mov,mp4,null \
  --enable-decoder=hevc,h264,prores,aac,pcm_s16le,pcm_f32le,wrapped_avframe --enable-hwaccel=hevc_videotoolbox,h264_videotoolbox,prores_videotoolbox --enable-parser=hevc,h264,aac,av1 \
  --enable-encoder=libx265,libsvtav1,aac_at,aac,hevc_videotoolbox,pcm_s16le,wrapped_avframe --enable-bsf=hevc_mp4toannexb,h264_mp4toannexb,aac_adtstoasc,av1_metadata,hevc_metadata,extract_extradata \
  --enable-filter=scale,format,fps,crop,trim,atrim,setpts,asetpts,amix,amerge,aresample,aformat,anull,null,ssim,split,setparams,volume,hwdownload \
  --extra-ldflags="-mmacosx-version-min=15.0" --extra-cflags="-mmacosx-version-min=15.0"
make -j$(sysctl -n hw.ncpu) ffmpeg ffprobe
cp ffmpeg $OUT/ffmpeg; strip $OUT/ffmpeg; codesign --force --sign - $OUT/ffmpeg; ls -la $OUT; otool -L $OUT/ffmpeg
