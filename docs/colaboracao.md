# Trabalhar em equipe

**Português** · [English](colaboracao.en.md)

Três modos, um formato só: cada projeto é uma pasta. Trocar de modo é copiar a pasta, e o histórico
vai junto. Nada disso é necessário para modelar sozinho.

| Modo | Precisa | Serve para |
|---|---|---|
| Pasta de rede | uma pasta compartilhada | poucas pessoas na mesma rede |
| Rede local | um computador ligado com o servidor | equipe com usuários e permissões |
| Servidor alugado | uma máquina alugada por você | equipe fora do escritório |

## 1. Pasta de rede

1. Crie o projeto no Fenkra dentro da pasta compartilhada.
2. Cada pessoa abre essa mesma pasta.

Duas gravações nunca acontecem ao mesmo tempo, e uma não apaga a lista de documentos da outra. Se as
duas editarem **o mesmo** documento sem reservar, a gravação mais recente fica como atual e a anterior
continua no histórico de versões. Quem enxerga a pasta enxerga tudo: a permissão é a da própria pasta.

## 2. Rede local

No computador que vai guardar os projetos:

```bash
cargo build --release -p fenkra-servidor
fenkra-servidor usuario D:/fenkra-dados maria admin
fenkra-servidor usuario D:/fenkra-dados joao projetista
fenkra-servidor usuario D:/fenkra-dados cliente leitor Kart
fenkra-servidor servir D:/fenkra-dados
```

A senha é pedida na hora (mínimo de 10 caracteres) e pode vir da variável `FENKRA_SENHA`.

Sem certificado, o servidor **só atende o próprio computador**. Para a equipe entrar pela rede há
duas formas.

**Com TLS.** Crie uma autoridade própria e um certificado para o computador servidor (uma vez, com o
OpenSSL). Troque `192.168.0.10` pelo endereço do servidor:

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

Entregue a cada pessoa **somente** `autoridade.pem`. As chaves ficam no servidor, e a da autoridade,
guardada fora dele. No cliente: `fenkra-servidor cliente --autoridade autoridade.pem 192.168.0.10:7745 joao projetos`.

**Com túnel SSH**, sem certificado (o servidor precisa do OpenSSH, recurso opcional do Windows e
padrão no Linux):

```bash
ssh -L 7745:127.0.0.1:7745 usuario@computador-servidor
```

Com o túnel aberto:

```bash
fenkra-servidor cliente 127.0.0.1:7745 joao criar Kart
fenkra-servidor cliente 127.0.0.1:7745 joao enviar Kart eixo.fkp "primeiro envio"
fenkra-servidor cliente 127.0.0.1:7745 joao documentos Kart
fenkra-servidor cliente 127.0.0.1:7745 joao baixar Kart 1 eixo-novo.fkp
fenkra-servidor cliente 127.0.0.1:7745 joao reservar Kart 1
fenkra-servidor cliente 127.0.0.1:7745 joao abrir Kart 1
```

Ao baixar ou enviar, um arquivo `.base` ao lado guarda de qual versão você partiu. Se alguém enviou
depois, o seu envio é recusado como conflito e o seu arquivo continua intacto.

## 3. Servidor alugado

Igual ao modo 2, numa máquina sua: com TLS, abra para a internet só a porta do servidor; com túnel,
só a do SSH. Rode como serviço com um usuário sem privilégio e pasta de dados legível só por ele.
Há limite de tentativas de senha, de tamanho de mensagem, de conexões e de tempo por conexão.

## Dentro do aplicativo

Arquivo > **Equipe…**: informe o servidor, o usuário e a senha (e o arquivo de autoridade, se usar
TLS). Dá para ver os projetos, receber um documento, enviar a peça aberta, reservar e ver quem está
em quê. A senha não é gravada.

## Sessão ao vivo

Na janela Equipe, com um projeto escolhido, **Transmitir esta peça** mostra um código (vale uma vez,
por 10 minutos). Quem digitar o código ainda precisa que você aceite, e precisa ter acesso ao projeto.
Quem assiste recebe a câmera e a peça (não a tela), só para leitura, e a peça sai da tela dele ao
sair ou quando você encerra. O aviso de sessão fica sempre visível. Nada fica gravado no servidor.

Quem assiste **não salva, não exporta e não copia** a peça: menus, atalhos, exportação, lote e cópia da
vista recusam com a explicação. No aviso da sessão você pode ligar **Permitir cópia** (desligada por
padrão). Sem ela, o servidor também não envia propriedades próprias, estudos, usinagem, requisitos e
custos de carbono.

O limite: o bloqueio vale dentro do Fenkra. A geometria chega ao computador de quem assiste, e outra
ferramenta pode extraí-la da memória. Além disso, quem tem acesso ao projeto pode receber pela janela
Equipe as versões já enviadas. Convide só quem você confia.

Quem assiste pode pedir o controle da **câmera** (você concede e retoma) e todos podem conversar por
texto. Editar a peça continua só com o dono. Voz e gravação não existem.

## Cópia, volta e mudança de lugar

```bash
fenkra-servidor copia D:/fenkra-dados E:/copias/2026-12-25
```

Pode rodar com o servidor ligado. Para voltar uma cópia ou trocar de máquina, sirva a partir da pasta
copiada. A cópia leva o arquivo de usuários (com o hash das senhas): guarde-a com o mesmo cuidado.

Atualizar é trocar o executável e reiniciar; faça uma cópia antes.

## O que ainda não existe

- Na tela do aplicativo: cadastro de usuários, histórico de versões e liberação (ficam na linha de comando).
- Arquivos de malha ou textura citados pela peça não vão junto no envio.
- Ramos pelo servidor e renovação automática de certificado.
