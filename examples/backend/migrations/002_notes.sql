create table if not exists notes (
    id serial primary key,
    user_id integer not null references users (id),
    body text not null,
    created timestamptz not null default now()
);
