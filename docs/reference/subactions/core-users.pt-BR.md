# Core / Users (subações)

Muda os membros dos grupos de usuários do Streamerz.

## Clear Users From Group

- Classe: subação
- Código: 10001
- Tipo: ClearUsersFromGroup
- Categoria: Core/Users
- Requisitos: nada

Remove todos os usuários de um grupo de usuários.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupId` | O grupo de usuários. |

### Argumentos

Nenhum valor definido.

### Observações

- Só os membros são removidos. O grupo continua existindo.
- Se o grupo não existe, nada acontece.
- O Streamerz dispara o evento Cleared do grupo depois que os membros são removidos.
