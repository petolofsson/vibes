class Vibes < Formula
  desc "Terminal music player with lyrics, playlists and a YouTube Music preview"
  homepage "https://github.com/petolofsson/vibes"
  url "https://github.com/petolofsson/vibes/releases/download/v0.1.0-preview.1/vibes-linux-x86_64.tar.gz"
  version "0.1.0-preview.1"
  sha256 "91ab4a1477a7e5531a7a545e6bed86636c228a000cca6ed0b80c1bb1aff0db2c"

  depends_on arch: :x86_64
  depends_on :linux

  def install
    bin.install "vibes"
    pkgshare.install "assets/fonts", "COMMIT", "RUSTC"
    doc.install "README.md", "licenses"
    return if quiet_system(bin/"vibes", "--version")

    odie "Cannot run vibes. Check for glibc 2.35+ and system libdbus-1.so.3."
  end

  def caveats
    <<~EOS
      Run vibes setup to choose a music source, or vibes --demo for a silent tour.
      Playback requires system mpv 0.42+ at /usr/bin/mpv.
      YouTube Music requires your own Google Desktop client and yt-dlp.
      Optional Vibes Mono fonts are in #{pkgshare}/fonts.
    EOS
  end

  test do
    report = JSON.parse(shell_output("#{bin}/vibes --no-config doctor --json"))
    assert_equal "skipped", report.dig("data", "network")
    assert_path_exists pkgshare/"fonts/vibes-mono-nerd-font/VibesMonoNerdFont.ttc"
    assert_path_exists pkgshare/"fonts/vibes-mono/VibesMono-Regular.ttf"
  end
end
