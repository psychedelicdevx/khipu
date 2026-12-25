create table if not exists audit (
    id integer primary key,
    at integer not null,
    request text not null,
    ip text not null,
    event text not null,
    user text not null
);
