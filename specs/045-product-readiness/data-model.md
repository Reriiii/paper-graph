# State

A package is a new folder of known files. The data directory and credentials retain existing precedence. No migration.

A draft belongs to the new chat or a saved conversation. A pending receipt blocks sending until resolved or deliberately dismissed. A failed turn keeps its question. Only an unchanged draft for the failed turn may be sent directly as a retry. A saved question can be restored for editing into an empty composer. Activity supplies the last observed stage and model when available.
