-- hush-pmanager — Supabase table for encrypted sync records.
-- Run this once in your Supabase project: SQL Editor -> New query -> Run.
-- Every row contains ONLY ciphertext (XChaCha20-Poly1305) produced on your
-- device. Supabase never sees your passwords or master key.

create table if not exists public.hush_vault_records (
    vault_id    text        not null,
    item_id     text        not null,
    ciphertext  text        not null,
    version     bigint      not null default 0,
    updated_at  bigint      not null default 0,
    deleted     boolean     not null default false,
    primary key (vault_id, item_id)
);

create index if not exists hush_records_vault_idx
    on public.hush_vault_records (vault_id);

alter table public.hush_vault_records enable row level security;

-- Permissive policies: rows are end-to-end encrypted; `vault_id` is your
-- vault's random public identifier (treat your Supabase key like a password).
-- For stricter setups, replace these with per-user policies keyed on
-- auth.uid() and store only your own vault_id there.
drop policy if exists "hush select" on public.hush_vault_records;
drop policy if exists "hush insert" on public.hush_vault_records;
drop policy if exists "hush update" on public.hush_vault_records;
drop policy if exists "hush delete" on public.hush_vault_records;

create policy "hush select" on public.hush_vault_records
    for select using (true);
create policy "hush insert" on public.hush_vault_records
    for insert with check (true);
create policy "hush update" on public.hush_vault_records
    for update using (true) with check (true);
create policy "hush delete" on public.hush_vault_records
    for delete using (true);
