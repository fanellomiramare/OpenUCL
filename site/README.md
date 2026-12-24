# The site openucl.org

Built with [Hugo](https://gohugo.io/) Extended, 0.173.0 or later. From this folder:

```sh
hugo server                  # to work on it, at http://localhost:1313
hugo --cleanDestinationDir   # writes it in public/
python tools/check_links.py  # after hugo: links, anchors, headings
```

- **Text**: `content/`. The pages of `docs/`, with their images and the PDF guides, are read from there: correct them in `docs/`, never here.
- **Errors of ProUCL**: the tables on the home and on *Coming from ProUCL* come from `docs/differences-from-proucl.md`.
- **Numbers of the validation**: written on the home and on *Validation*. If `docs/validation.md` no longer says them, Hugo stops and names the number.
- **A new release**: `version` in `hugo.toml`, a page in `content/news/`, then the guides.
- **Guides as web pages**: `python tools/guides.py user-guide.html technical-guide.html`, with the pages built by Typst.
