#!/usr/bin/env bash
# Baut das kleine, statisch gebundene ffmpeg für Knips nach vendor/. Läuft unter macOS, Linux und Windows (MSYS2, UCRT64).
# Quellen kommen in festen Fassungen aus dem Netz und werden gegen ihre Prüfsumme geprüft.
#   scripts/build_ffmpeg.sh            baut
#   scripts/build_ffmpeg.sh --quellen  lädt nur die Quelltexte (liegen den Releases bei)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); OUT=$ROOT/vendor; W=${KNIPS_BAU:-$ROOT/target/ffmpeg-bau}; Q=$W/quellen; P=$W/fertig; mkdir -p "$OUT" "$Q" "$P"
case "$(uname -s)" in Darwin) OS=mac;; Linux) OS=linux;; MINGW*|MSYS*|UCRT*) OS=win;; *) echo "Unbekanntes System"; exit 1;; esac
N=$(getconf _NPROCESSORS_ONLN 2>/dev/null || sysctl -n hw.ncpu)

quellen() { cat <<'L'
ffmpeg-9.1.tar.xz 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz
x265_4.4.tar.gz b33b181351b004994cc02a92b4d24f389c2d666caf5edb8a96a43422e0989aee https://github.com/Multicorewareinc/x265/releases/download/4.4/x265_4.4.tar.gz
SVT-AV1-v4.3.0.tar.gz 95ce8fc2381ba707e65ac8b9b2e165915bfbe9cd4d2f7b0f58d64ce31bd98f6d https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v4.3.0/SVT-AV1-v4.3.0.tar.gz
L
[[ $OS == mac && ${1:-} != alle ]] || cat <<'L'
x264-b35605ac.tar.gz cd71a7515b0e9a012e1ac9b1f8415bebcaf6fc97d4db32286642ac4c0fbe24f9 https://code.videolan.org/videolan/x264/-/archive/b35605ace3ddf7c1a5d67a2eb553f034aef41d55/x264-b35605ace3ddf7c1a5d67a2eb553f034aef41d55.tar.gz
dav1d-1.6.0.tar.xz bf6e056c1260cd0de03bacc41a49c738809750c7c3544ec2629070dc512562b7 https://downloads.videolan.org/pub/videolan/dav1d/1.6.0/dav1d-1.6.0.tar.xz
nv-codec-headers-13.1.15.0.tar.gz 52532ceade3d5c1af62624986f13cf01b63c910576b08c0c278756c5e4b41ad0 https://github.com/FFmpeg/nv-codec-headers/releases/download/n13.1.15.0/nv-codec-headers-13.1.15.0.tar.gz
L
}
summe() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
hole() { while read -r f s u; do [[ -f $Q/$f && $(summe "$Q/$f") == "$s" ]] && continue; curl -fsSL --retry 4 -o "$Q/$f" "$u"; [[ $(summe "$Q/$f") == "$s" ]] || { echo "Prüfsumme stimmt nicht: $f"; exit 1; }; done < <(quellen "$@"); }
if [[ ${1:-} == --quellen ]]; then hole alle; ls -la "$Q"; exit; fi
hole
aus() { rm -rf "$W/$2"; mkdir -p "$W/$2"; tar -xf "$Q/$1" -C "$W/$2" --strip-components=1; }
export PKG_CONFIG_LIBDIR=$P/lib/pkgconfig PKG_CONFIG_PATH=
CM=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$P" -DCMAKE_INSTALL_LIBDIR=lib -DBUILD_SHARED_LIBS=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON); CF="-O3 -ffile-prefix-map=$W=."; LD=""
if [[ $OS == mac ]]; then CM+=(-DCMAKE_OSX_DEPLOYMENT_TARGET=15.0); CF="$CF -mmacosx-version-min=15.0"; LD="-mmacosx-version-min=15.0"; fi
CM+=(-DCMAKE_C_FLAGS="$CF" -DCMAKE_CXX_FLAGS="$CF")

# x265, nur in 10 Bit: So kodiert Knips immer.
if [[ ! -f $P/lib/pkgconfig/x265.pc ]]; then aus x265_4.4.tar.gz x265; cmake -S "$W/x265/source" -B "$W/x265/bau" "${CM[@]}" -DHIGH_BIT_DEPTH=ON -DENABLE_SHARED=OFF -DENABLE_CLI=OFF -DENABLE_LIBNUMA=OFF; ninja -C "$W/x265/bau" install; fi
if [[ ! -f $P/lib/pkgconfig/SvtAv1Enc.pc ]]; then aus SVT-AV1-v4.3.0.tar.gz svt; cmake -S "$W/svt" -B "$W/svt/bau" "${CM[@]}" -DBUILD_APPS=OFF -DBUILD_TESTING=OFF -DSVT_AV1_LTO=OFF; ninja -C "$W/svt/bau" install; fi
EXTRA=()
if [[ $OS != mac ]]; then
  if [[ ! -f $P/lib/pkgconfig/x264.pc ]]; then aus x264-b35605ac.tar.gz x264; (cd "$W/x264" && ./configure --prefix="$P" --enable-static --enable-pic --disable-cli --disable-opencl --extra-cflags="$CF" && make -j"$N" && make install-lib-static); fi
  if [[ ! -f $P/lib/pkgconfig/dav1d.pc ]]; then aus dav1d-1.6.0.tar.xz dav1d; meson setup "$W/dav1d/bau" "$W/dav1d" --prefix="$P" --libdir=lib --buildtype=release --default-library=static -Denable_tools=false -Denable_tests=false; ninja -C "$W/dav1d/bau" install; fi
  if [[ ! -f $P/lib/pkgconfig/ffnvcodec.pc ]]; then aus nv-codec-headers-13.1.15.0.tar.gz nv; make -C "$W/nv" PREFIX="$P" install; fi
  # Zwischenstufe der Aufnahme (x264, Grafikkarte), Wiedergabe im Editor und Vorschaubilder
  EXTRA=(--enable-libx264 --enable-libdav1d --enable-ffnvcodec --enable-nvenc --enable-encoder=libx264,h264_nvenc,rawvideo,pcm_f32le,aac --enable-decoder=libdav1d,rawvideo --enable-demuxer=matroska,rawvideo,pcm_f32le,pcm_s16le,image2 --enable-muxer=matroska,rawvideo,pcm_f32le,pcm_s16le,wav --enable-filter=showwavespic,setsar,pad,aevalsrc)
  [[ $OS == win ]] && EXTRA+=(--enable-mediafoundation --enable-encoder=h264_mf --enable-w32threads --disable-pthreads) || EXTRA+=(--enable-pthreads)
  LD="$LD -static-libgcc -static-libstdc++"; [[ $OS == win ]] && LD="-static"
else EXTRA=(--cc=clang --enable-videotoolbox --enable-audiotoolbox --enable-encoder=aac_at,hevc_videotoolbox --enable-hwaccel=hevc_videotoolbox,h264_videotoolbox,prores_videotoolbox); fi
aus ffmpeg-9.1.tar.xz ffmpeg; cd "$W/ffmpeg"
./configure --prefix=/knips --enable-gpl --disable-everything --disable-autodetect --disable-doc --disable-debug --disable-network \
  --disable-ffplay --disable-ffprobe --disable-avdevice --enable-libx265 --enable-libsvtav1 --pkg-config=pkg-config --pkg-config-flags=--static \
  --enable-protocol=file,pipe --enable-demuxer=mov,concat,wav --enable-muxer=mov,mp4,null \
  --enable-decoder=hevc,h264,prores,aac,pcm_s16le,pcm_f32le,wrapped_avframe --enable-parser=hevc,h264,aac,av1 \
  --enable-encoder=libx265,libsvtav1,aac,pcm_s16le,wrapped_avframe \
  --enable-bsf=hevc_mp4toannexb,h264_mp4toannexb,aac_adtstoasc,av1_metadata,hevc_metadata,extract_extradata \
  --enable-filter=scale,format,fps,crop,trim,atrim,setpts,asetpts,amix,amerge,aresample,aformat,anull,null,ssim,split,setparams,volume,hwdownload \
  --extra-cflags="$CF" --extra-ldflags="$LD" "${EXTRA[@]}" || { tail -40 ffbuild/config.log; exit 1; }
make -j"$N" ffmpeg$([[ $OS == win ]] && echo .exe || true)
B=ffmpeg; [[ $OS == win ]] && B=ffmpeg.exe; cp $B "$OUT/$B"; strip "$OUT/$B"; [[ $OS == mac ]] && codesign --force --sign - "$OUT/$B"
"$OUT/$B" -hide_banner -version | head -1; ls -la "$OUT"
