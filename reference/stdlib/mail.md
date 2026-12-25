# Mail

`Mail` is a message and `Smtp` a server that takes it to the people it is for. Sending is `uses Net`.

## Mail, Attachment

A `Mail` has these fields; all but the first three may be left out:

| Field | Holds |
|---|---|
| `sender` | the address it comes from, as `ada@example.com` or `Ada <ada@example.com>` |
| `to`, `cc` | lists of addresses |
| `bcc` | a list of addresses that get the message and are not named in it |
| `subject` | one line |
| `text`, `html` | the message as text, as HTML, or both; a mail program shows the one it prefers |
| `reply_to` | the address for answers, when it is not the sender's |
| `headers` | a record of further headers |
| `attachments` | a list of `Attachment { name, data, kind }`: a file name, a string or bytes, and a type such as `"image/png"`, which is `application/octet-stream` when it is left out |

Every text may hold any characters. What mail cannot carry as it is, is encoded.

## source

```text
fn Mail.source(self) -> string
```

The message as it is sent, with its date and a number of its own.

```js
let mail = Mail {
    sender: "Ada <ada@example.com>",
    to: ["bob@example.com"],
    subject: "Grüße",
    text: "See you at 5 = 17:00.",
    attachments: [Attachment { name: "notes.txt", data: "bring cake" }],
}
let lines = mail.source().lines()
print(lines[0])
print(lines[1])
```

```output
From: Ada <ada@example.com>
Subject: =?UTF-8?B?R3LDvMOfZQ==?=
```

A line break in an address, a subject, a header or a file name is an error and not sent, so text from a form cannot add a header or a recipient:

| Case | Error |
|---|---|
| a line break in the subject | `'subject' should be one line without control characters, got "Hi\nBcc: x@example.com"` |
| something that is not an address | `'to' should be an address such as ada@example.com or Ada <ada@example.com>, got "ada"` |
| a header that `Mail` writes itself | `'headers' should name headers that Mail does not write itself, such as X-Campaign, got "Bcc"` |

Addresses are ASCII, as most servers ask for; the name before one need not be.

## Smtp.connect

```text
fn Smtp.connect(url: string) -> Smtp uses Net
```

A mail server, named by a URL such as `smtp://user:password@smtp.example.com`. The connection is made by `send`.

| URL | Connection |
|---|---|
| `smtp://` | port 587, and TLS before anything is said; a server that does not offer it is an error |
| `smtps://` | port 465, with TLS from the start |
| `smtp://localhost:1025?sslmode=disable` | without TLS, for a test server on the same computer |

`?sslrootcert=ca.pem` trusts the certificates in that file. An `@`, `/`, `?` or `%` in the user or password is written as `%40`, `%2F`, `%3F` or `%25`.

| Case | Error |
|---|---|
| a URL for something else | `'url' should be a mail server such as smtp://user:password@smtp.example.com` |

## send

```text
fn Smtp.send(self, mail: Mail) -> list<Delivery> uses Net
```

Sends the message, and gives a `Delivery` for every address in `to`, `cc` and `bcc`: the `address`, whether the server `accepted` it, and its `answer`. One address that is refused does not keep the message from the others. An address that is there twice gets one message.

```js
let url = Process.env("SMTP_URL")
if url != none {
    let post = Smtp.connect(url ?? "")
    let mail = Mail { sender: "ada@example.com", to: ["bob@example.com"], subject: "Hi", text: "Hello Bob" }
    for delivery in post.send(mail) {
        if !delivery.accepted {
            print("not to ${delivery.address}: ${delivery.answer}")
        }
    }
}
```

Accepted means that the server took the message over. Whether it arrives is decided later, and a failure comes back to the sender as a mail.

| Case | Error |
|---|---|
| nobody to send to | `'to' should name at least one address, got an empty list` |
| no server there | `cannot reach smtp.example.com:587: ` and the reason |
| a server without TLS | `the mail server at localhost:25 does not offer TLS; add ?sslmode=disable to the URL to send without it` |
| a wrong password | `the mail server at smtp.example.com:587 refused: 535 5.7.8 ` and the server's text |
| neither way to sign in that Khipu knows | `the mail server at localhost:587 offers neither PLAIN nor LOGIN to sign in with` |
