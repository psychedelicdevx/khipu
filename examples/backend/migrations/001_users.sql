create table if not exists users (
    id serial primary key,
    name text unique not null,
    hash text not null,
    created timestamptz not null default now()
);
