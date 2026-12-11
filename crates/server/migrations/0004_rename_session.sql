-- 送り手の列の名を、castlist の新しい名（アクター → セッション）に合わせる（4.0.0。t-2gjz）。行の中身は替えない。
-- 列の意味は docs/src/db.md。
--
-- trigger（senders_no_update・senders_no_delete）は列を名指さないので、そのまま残る。messages.sender_id の外のキーは
-- senders(id) を指すので、列の名を替えても崩れない。索引は名に actor が入るので、落として作り直す。
-- この移行を当てた DB は、3.x の image では開けない（3.x は actor_* の列を読む）。戻すのは、入れ替えの前の写しから。
alter table senders rename column actor_issuer to session_issuer;
alter table senders rename column actor_ref to session_ref;
alter table senders rename column actor_id to session_id;
alter table senders rename column actor_name to session_name;
alter table senders rename column actor_kind to session_kind;
drop index senders_actor;
create index senders_session on senders(session_id);
