# Working as a team

[Português](colaboracao.md) · **English**

Three modes, one format: each project is a folder. Switching modes means copying the folder, and the
history goes with it. None of this is needed to model on your own.

| Mode | Needs | Good for |
|---|---|---|
| Network folder | a shared folder | a few people on the same network |
| Local network | a computer running the server | a team with users and permissions |
| Rented server | a machine you rent | a team outside the office |

## 1. Network folder

1. Create the project in Fenkra inside the shared folder.
2. Each person opens that same folder.

Two saves never happen at the same time, and one does not erase the other's document list. If both edit
**the same** document without reserving it, the latest save becomes current and the previous one stays in
the version history. Whoever sees the folder sees everything: permission is that of the folder itself.

## 2. Local network

On the computer that will keep the projects:

```bash
cargo build --release -p fenkra-servidor
fenkra-servidor usuario D:/fenkra-dados maria admin
fenkra-servidor usuario D:/fenkra-dados joao projetista
fenkra-servidor usuario D:/fenkra-dados cliente leitor Kart
fenkra-servidor servir D:/fenkra-dados
```

The password is asked for at that moment (at least 10 characters) and can come from the `FENKRA_SENHA`
variable.

Without a certificate, the server **only serves its own computer**. There are two ways for the team to
connect over the network.

**With TLS.** Create your own authority and a certificate for the server computer (once, with OpenSSL).
Replace `192.168.0.10` with the server address:

```bash
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 730 -subj "/CN=Equipe" \
  -addext "basicConstraints=critical,CA:TRUE" -keyout autoridade-chave.pem -out autoridade.pem
openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -subj "/CN=servidor" \
  -keyout servidor-chave.pem -out pedido.csr
printf 'basicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:192.168.0.10\n' > ext.txt
openssl x509 -req -in pedido.csr -CA autoridade.pem -CAkey autoridade-chave.pem -CAcreateserial \
  -days 730 -extfile ext.txt -out servidor.pem

fenkra-servidor servir D:/fenkra-dados --endereco 0.0.0.0 --certificado servidor.pem --chave servidor-chave.pem
```

Give each person **only** `autoridade.pem`. The keys stay on the server, and the authority key is kept off
it. On the client: `fenkra-servidor cliente --autoridade autoridade.pem 192.168.0.10:7745 joao projetos`.

**With an SSH tunnel**, without a certificate (the server needs OpenSSH, an optional feature on Windows and
standard on Linux):

```bash
ssh -L 7745:127.0.0.1:7745 usuario@computador-servidor
```

With the tunnel open:

```bash
fenkra-servidor cliente 127.0.0.1:7745 joao criar Kart
fenkra-servidor cliente 127.0.0.1:7745 joao enviar Kart eixo.fkp "primeiro envio"
fenkra-servidor cliente 127.0.0.1:7745 joao documentos Kart
fenkra-servidor cliente 127.0.0.1:7745 joao baixar Kart 1 eixo-novo.fkp
fenkra-servidor cliente 127.0.0.1:7745 joao reservar Kart 1
fenkra-servidor cliente 127.0.0.1:7745 joao abrir Kart 1
```

When you download or upload, a `.base` file next to yours records which version you started from. If
someone uploaded after that, your upload is refused as a conflict and your file stays intact.

## 3. Rented server

Same as mode 2, on a machine of yours: with TLS, open only the server port to the internet; with a tunnel,
only the SSH port. Run it as a service under an unprivileged user with a data folder only that user can
read. There are limits on password attempts, message size, connections and time per connection.

## Inside the application

File > **Team…** (`Equipe…`): enter the server, user and password (and the authority file, if you use TLS).
You can see the projects, receive a document, send the open part, reserve it and see who is working on what.
The password is not saved.

## Live session

In the Team window, with a project selected, **Broadcast this part** shows a code (valid once, for 10
minutes). Whoever types the code still needs you to accept, and needs access to the project. Viewers receive
the camera and the part (not your screen), read-only, and the part leaves their screen when they leave or
when you end the session. The session notice is always visible. Nothing is stored on the server.

Viewers **cannot save, export or copy** the part: menus, shortcuts, export, batch and view copy refuse with
an explanation. In the session notice you can turn on **Allow copying** (off by default). Without it, the
server also does not send custom properties, studies, machining, requirements or carbon costs.

The limit: the block applies inside Fenkra. The geometry does reach the viewer's computer, and another tool
could extract it from memory. Also, anyone with access to the project can receive the versions already
uploaded through the Team window. Invite only people you trust.

A viewer can ask for **camera** control (you grant it and take it back), and everyone can chat by text. Only
the owner edits the part. There is no voice and no recording.

## Backup, restore and moving

```bash
fenkra-servidor copia D:/fenkra-dados E:/copias/2026-12-25
```

It can run while the server is on. To restore a copy or move to another machine, serve from the copied
folder. The copy includes the users file (with password hashes): protect it with the same care.

Updating means replacing the executable and restarting; make a copy first.

## What does not exist yet

- In the application screens: user registration, version history and release (these stay on the command line).
- Mesh or texture files referenced by the part are not sent with it.
- Branches through the server and automatic certificate renewal.
