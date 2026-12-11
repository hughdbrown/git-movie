Every visual is `{id, kind, params}` plus optional timing (`sync_to: "cue:<visual id>"`, or `start` and `duration` in seconds from the start of the scene). `commit` values are shas as they appear in refs. `lines` are `[first, last]`, 1-based, inclusive. Dates are `YYYY-MM-DD`.

| kind | params | shows |
|---|---|---|
| `title_card` | `title`, `subtitle?` | A full-screen title. |
| `text_card` | `heading?`, `lines` (1-6 short strings) | A heading and bullet lines that appear one by one. |
| `timeline` | `markers?`: `[{date, label}]`, `phases?`: `[{start, end, label}]` | Commits over time as bars, phases as bands, markers at turning points. |
| `code_view` | `commit`, `path`, `lines?`, `highlight?`: `[[first, last], ...]`, `annotations?`: `[{line, text}]` | Syntax-highlighted code at one commit; scrolls when long. |
| `diff_view` | `to`, `path`, `from?` (default: the parent of `to`), `focus_lines?` (in the new file) | An animated before/after diff: deletions fade, additions arrive. |
| `code_morph` | `path`, `steps`: 2-6 of `{commit, lines?, label?}`, `symbol?` (a function or type name to follow when a step has no `lines`) | One piece of code changing shape across several commits. |
| `algorithm_explainer` | `commit`, `path`, `lines`, `steps`: 1-6 of `{text, lines?}` | Code on the left, numbered plain-language steps on the right; each step lights up its lines. |
| `feature_lifeline` | `features`: 1-8 of `{name, start, end?, intensified?: [date]}` | Swim lanes: when each feature lived, with marks where it intensified. |
| `stats_counter` | `stats`: 1-4 of `{label, value}` or `{label, metric}`; `metric` is one of `commits`, `authors`, `lines_added`, `lines_deleted`, `modules`, `days` | Numbers counting up. |
| `quote_commit_message` | `commit` | A commit message as a quotation, with author and date. |
| `transition` | `style`: `cut`, `fade` or `wipe` | How the next visual enters. |
| `churn_heatmap` | `top?` (number of modules) | Modules against time, coloured by lines changed. (placeholder card for now) |
| `treemap_evolution` | none | The file tree growing over time. (placeholder card for now) |
| `architecture_diagram` | `commit?`, `compare_to?` | Modules and dependencies at a commit. (placeholder card for now) |
| `author_activity` | none | Who worked when. (placeholder card for now) |
