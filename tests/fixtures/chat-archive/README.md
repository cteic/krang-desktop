# Made-up chat archive

A small archive in the shape of the real one, for tests, pictures and
demos. Every name, date and message here is invented. No test or picture
reads the real archive.

- `index.csv`: one row a chat, with `created, updated, source, messages,
  title, folder, scope, domain, id, path`.
- `chats/<source>/<yyyy-mm>/<name>.md`: front matter, then one `## <role>
  <date>` section a message. A role is `user`, `assistant` or
  `speaker-unknown`.

There is no `chats.sqlite` here: the importer does not read it.

`scripts/make-chat-archive.py <folder>` writes this folder again.
