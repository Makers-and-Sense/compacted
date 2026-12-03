# compacted

Your year with coding agents, stitched into one page. Run it where you like:

```sh
npx compacted
```

It reads the session history your coding agents keep on this computer (Claude Code, Codex, Pi, OpenCode, Cursor, Amp, Cline, Roo Code, Kilo Code, Gemini CLI, Copilot CLI, Droid, Grok CLI and Antigravity), writes `compacted-YEAR.html` in the current folder, and opens it. Nothing leaves your computer unless you choose to publish it to [compacted.dev](https://compacted.dev), where you can edit it, leave sections out, and share a link.

`npx compacted --help` lists the other commands. The code is at https://github.com/Makers-and-Sense/compacted.

This package holds a small launcher. The program itself is a prebuilt binary in one of `compacted-darwin-arm64`, `compacted-darwin-x64`, `compacted-linux-arm64`, `compacted-linux-x64` or `compacted-windows-x64`, which npm installs for your platform.
