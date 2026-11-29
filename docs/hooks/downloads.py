# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Marc Hoffmann (b14ckyy)
"""mkdocs hook: the download section of the installation page.

Replaces the marker line `<!-- kite:downloads -->` with one tab per platform, each with direct links to
the release files of the version in package.json. The file names carry the version, so GitHub's
`/releases/latest/download/<name>` cannot address them; the links are made here, at build time.

A pre-release version (`2.0.0-b2`, `2.1.0-dev`) gets no direct links: its docs are "Dev" or a line before
its final release, and the files a reader should take are on the releases page.

The links of a final version point at files that exist only once the release is published: between the
tag push and the upload they answer 404.
"""

import json
import os

PAGE = "getting-started/installation.md"
MARKER = "<!-- kite:downloads -->"
REPO = "https://github.com/b14ckyy/Kite-GC"
TESTFLIGHT = "https://testflight.apple.com/join/nHHaavXa"
PLAY = "https://play.google.com/store/apps/details?id=com.kitegc.app"

PRE_RELEASE = """!!! info "Kite {version} is a pre-release"
    This is the documentation of a version that is not released yet, so it has no direct downloads.
    Betas, release candidates and their files are on the [GitHub releases page]({repo}/releases);
    the iPhone and iPad beta is on [TestFlight]({testflight}).
"""

RELEASE = """=== "Windows"

    [Installer (.exe)]({base}/KiteGC_Windows_x64_{version}_installer.exe){{ .md-button .md-button--primary }}
    [Portable (.zip)]({base}/KiteGC_Windows_x64_{version}_portable.zip){{ .md-button }}

    For 64-bit Windows. The installer installs for you or for all users.

=== "Linux"

    | | x64 | arm64 |
    |---|---|---|
    | Debian / Ubuntu | [.deb]({base}/KiteGC_Linux_x64_{version}_installer.deb) | [.deb]({base}/KiteGC_Linux_arm64_{version}_installer.deb) |
    | Fedora / openSUSE | [.rpm]({base}/KiteGC_Linux_x64_{version}_installer.rpm) | [.rpm]({base}/KiteGC_Linux_arm64_{version}_installer.rpm) |
    | Portable | [.zip]({base}/KiteGC_Linux_x64_{version}_portable.zip) | [.zip]({base}/KiteGC_Linux_arm64_{version}_portable.zip) |

    Read [Linux](#linux) below for the commands and for the systems these downloads run on.

=== "macOS"

    [Installer (.dmg)]({base}/KiteGC_macOS_universal_{version}_installer.dmg){{ .md-button .md-button--primary }}
    [Standalone app (.zip)]({base}/KiteGC_macOS_universal_{version}_standalone.zip){{ .md-button }}

    One universal build for Apple Silicon and Intel, for macOS 13 (Ventura) or newer.

=== "Android"

    [Get it on Google Play]({play}){{ .md-button .md-button--primary }}

    Without Google Play, install the package yourself:
    [arm64 (.apk)]({base}/KiteGC_Android_arm64_{version}_installer.apk), or
    [armv7 (.apk)]({base}/KiteGC_Android_armv7_{version}_installer.apk) if the arm64 one does not install
    (32-bit Android). See [Android](#android) below.

=== "iPhone / iPad"

    [Join the beta on TestFlight]({testflight}){{ .md-button .md-button--primary }}

    A public beta; the App Store version follows later. See [iPhone and iPad](#iphone-and-ipad) below.

These are the files of **Kite {version}**. Betas, release candidates and older versions are on the
[GitHub releases page]({repo}/releases).
"""


def _version(config):
    root = os.path.dirname(os.path.abspath(config["config_file_path"]))
    with open(os.path.join(root, "package.json"), encoding="utf-8") as f:
        return json.load(f)["version"]


def on_page_markdown(markdown, page, config, files):
    if page.file.src_uri != PAGE or MARKER not in markdown:
        return markdown
    version = _version(config)
    if "-" in version:
        block = PRE_RELEASE.format(version=version, repo=REPO, testflight=TESTFLIGHT)
    else:
        block = RELEASE.format(
            version=version,
            base=f"{REPO}/releases/download/v{version}",
            play=PLAY,
            testflight=TESTFLIGHT,
            repo=REPO,
        )
    return markdown.replace(MARKER, block)
