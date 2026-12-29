# Sourced by the packaging scripts: the applications that can be packaged.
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
    pixel-hub) echo Hub ;;
    *) echo "unknown application: $1" >&2; return 1 ;;
  esac
}
