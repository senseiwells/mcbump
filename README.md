# mcbump

This is a fun little project written by myself over a weekend (no vibecoding) that solves one of my most hated tasks; updating dependency versions for my Minecraft mods. I maintain over 10 different Minecraft mods/libraries and often the most painful (and least fun) part of updating to a new version is just bumping all the dependencies. This cli tool scrapes your build files to find the mavens you have configured and automatically looks up all the dependencies you have declared in your `libs.versions.toml` version catalog to see what needs updating.

I should note that this tool is entirely written for *my* needs, a lot of the code relies on specific standards I follow and thus will probably not work out of the box for your projects. A lot of the code is also just really jank; managing versions is really hard when people like to not conform to versioning standards. There are a few hard-coded edge cases for specific mods/libraries which I use, you may need to add to these if you use mods that have weird versioning (and feel free to make a pr).

## Getting Started

You can install the tool with:
```sh
cargo install --git https://github.com/senseiwells/mcbump
```

Once installed you can then open up any Minecraft project and run the `mcbump` command.
You can use `mcbump --help` for a detailed list of options and what they do, but briefly:
```sh
mcbump --dir <project-dir> --dry-run 26.4
```

You can specify the project directory using `--dir` or `-d`, by default it uses the working directory. You can specify a dry run using `--dry-run` or `-n` which doesn't write anything to disk. And you can specify the version you want to target, you can specify `latest` to use the most recent version (including snapshots), specify a valid minecraft version (e.g. 26.4), or leave blank to use the project's current version.

## License

Distributed under the MIT License. See [MIT License](https://opensource.org/licenses/MIT) for more information.