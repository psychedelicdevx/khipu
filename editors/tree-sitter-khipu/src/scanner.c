#include "tree_sitter/parser.h"

enum { BLOCK_COMMENT, INSIDE_TEXT };

void *tree_sitter_khipu_external_scanner_create(void) { return 0; }
void tree_sitter_khipu_external_scanner_destroy(void *payload) {}
unsigned tree_sitter_khipu_external_scanner_serialize(void *payload, char *buffer) { return 0; }
void tree_sitter_khipu_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {}

static bool take(TSLexer *lexer, char wanted) {
    if (lexer->lookahead != wanted) return false;
    lexer->advance(lexer, false);
    return true;
}

bool tree_sitter_khipu_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid) {
    if (!valid[BLOCK_COMMENT] || valid[INSIDE_TEXT]) return false;
    while (lexer->lookahead == ' ' || (lexer->lookahead >= '\t' && lexer->lookahead <= '\r')) {
        lexer->advance(lexer, true);
    }
    if (!take(lexer, '/') || !take(lexer, '*')) return false;
    for (unsigned depth = 1; depth > 0;) {
        if (lexer->eof(lexer)) return false;
        if (take(lexer, '/')) {
            while (take(lexer, '/')) {}
            if (take(lexer, '*')) depth++;
        } else if (take(lexer, '*')) {
            while (take(lexer, '*')) {}
            if (take(lexer, '/')) depth--;
        } else {
            lexer->advance(lexer, false);
        }
    }
    lexer->result_symbol = BLOCK_COMMENT;
    return true;
}
