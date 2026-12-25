# Hospedagem paga: arquitetura e custos (estudo)

Nada aqui foi contratado nem publicado. Só começa depois de empresa aberta, contrato e termos de LGPD
(B593).

## Arquitetura

- Uma máquina virtual por região, com o mesmo `fenkra-servidor`, um processo e uma pasta de dados por
  cliente (isolamento por usuário do sistema), sem banco de dados.
- Na frente, a camada cifrada. Antes de vender é preciso ter TLS no próprio servidor e cliente
  (`rustls`) ou um proxy TLS que o aplicativo saiba usar: túnel SSH não serve para cliente comum.
- Cópia diária cifrada em armazenamento de objetos, com teste de restauração mensal.
- Monitoramento de disco, memória e falhas de entrada; auditoria guardada por cliente.

## O que falta no programa antes de vender

TLS embutido, hash de senha revisado (`argon2`), recuperação de senha, convite, cota de disco por
cliente, registro de auditoria com rotação, exclusão de dados a pedido e tela no aplicativo.

## Custos

Faixas de ordem de grandeza **sem cotação**: conferir os preços antes de decidir.

| Item | Por mês |
|---|---|
| Máquina virtual pequena (2 vCPU, 4 GB) | US$ 10 a 30 |
| 100 GB de disco | US$ 5 a 10 |
| Cópias em armazenamento de objetos (300 GB) | US$ 2 a 10 |
| Domínio e certificado | US$ 1 a 2 |

A infraestrutura de uma máquina fica em torno de US$ 20 a 50 por mês e atende várias equipes
pequenas. O custo que pesa é o resto: suporte, contabilidade, meio de pagamento, contrato e
responsabilidade pelos dados. O preço da assinatura deve partir das horas de suporte, não da máquina.
