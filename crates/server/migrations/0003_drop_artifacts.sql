-- ページと file の表を落とす（3.0.0。AI-59）。ページと file は artifact-shelf（https://github.com/uraitakahito/artifact-shelf）に
-- 移した。pagetray に残るのは、メッセージの記録（messages）と、その送り手（senders）だけ。列の意味は docs/src/db.md。
--
-- 指す側（子）から先に落とす: page_targets（pages を指す）・pages_fts（rowid が pages.id）→ pages → files → files_removed・removed。
-- 索引（pages_created・pages_waiting・pages_sender・page_targets_target・files_created・files_sender）は、表と一緒に消える。
-- senders は落とさない（messages が指す。足すだけの表なので、ページや file だけが指していた行も残る）。
--
-- VACUUM は移行の取引の中では流せない（SQLite が断る）ので、ここでは流さない。落とした表の空いた所は DB の file の中に残り、
-- file は小さくならない（次に書く物が使う）。GET /api/backup の写しは VACUUM INTO で作るので、写しは小さい。
drop table page_targets;
drop table pages_fts;
drop table pages;
drop table files;
drop table files_removed;
drop table removed;
