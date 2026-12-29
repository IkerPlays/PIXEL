# Sourced by the packaging scripts: the applications that can be packaged.
# The workflows build this list, so a new application does not touch them: GitHub
# refuses to publish a release when .github/workflows changed while it was building.
PIXEL_APPS="pixel-draw pixel-video pixel-motion pixel-3d pixel-audio pixel-assets pixel-vector pixel-recovery pixel-notes pixel-qr pixel-inspector pixel-photo pixel-subtitles pixel-slides pixel-font pixel-publisher pixel-comic pixel-code pixel-mockup pixel-texture pixel-cad pixel-engine pixel-recorder pixel-live pixel-hub"

app_label() {
  case "$1" in
    pixel-draw) echo Draw ;;
    pixel-audio) echo Audio ;;
    pixel-assets) echo Assets ;;
    pixel-video) echo Video ;;
    pixel-motion) echo Motion ;;
    pixel-3d) echo 3D ;;
    pixel-vector) echo Vector ;;
    pixel-recovery) echo Recovery ;;
    pixel-notes) echo Notes ;;
    pixel-qr) echo Qr ;;
    pixel-inspector) echo Inspector ;;
    pixel-photo) echo Photo ;;
    pixel-subtitles) echo Subtitles ;;
    pixel-slides) echo Slides ;;
    pixel-font) echo Font ;;
    pixel-publisher) echo Publisher ;;
    pixel-comic) echo Comic ;;
    pixel-code) echo Code ;;
    pixel-mockup) echo UI ;;
    pixel-texture) echo Texture ;;
    pixel-cad) echo Cad ;;
    pixel-engine) echo Engine ;;
    pixel-recorder) echo Recorder ;;
    pixel-live) echo Live ;;
    pixel-hub) echo Hub ;;
    *) echo "unknown application: $1" >&2; return 1 ;;
  esac
}
