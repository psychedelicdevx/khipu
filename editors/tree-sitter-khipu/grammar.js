const PREC = {
  pipe: -1,
  range: 0,
  coalesce: 1,
  or: 2,
  and: 3,
  equality: 4,
  comparison: 5,
  bitor: 6,
  bitxor: 7,
  bitand: 8,
  shift: 9,
  term: 10,
  factor: 11,
  unary: 12,
  call: 13,
};

const commaSep = (rule) => optional(seq(rule, repeat(seq(',', rule)), optional(',')));
const commaSep1 = (rule) => seq(rule, repeat(seq(',', rule)), optional(','));

module.exports = grammar({
  name: 'khipu',

  extras: ($) => [/\s/, $.comment, $.block_comment],

  externals: ($) => [$.block_comment, $._inside_text],

  word: ($) => $.identifier,

  conflicts: ($) => [
    [$._expression, $.struct_literal],
    [$.block, $.record],
    [$.test_block, $._expression],
    [$.type_declaration, $._expression],
    [$.setup_block, $.select_statement, $._expression, $.struct_literal],
    [$.block, $.select_statement, $.struct_literal],
    [$.select_arm, $._expression],
  ],

  rules: {
    source_file: ($) => repeat($._statement),

    _statement: ($) =>
      choice(
        $.let_statement,
        $.function_declaration,
        $.return_statement,
        $.if_statement,
        $.while_statement,
        $.for_statement,
        $.break_statement,
        $.continue_statement,
        $.import_statement,
        $.struct_declaration,
        $.enum_declaration,
        $.type_declaration,
        $.test_block,
        $.setup_block,
        $.select_statement,
        $.assignment,
        $.expression_statement,
      ),

    let_statement: ($) =>
      seq(
        'let',
        choice(
          seq(field('name', $.identifier), optional(seq(':', field('type', $._type)))),
          field('pattern', $._parts_pattern),
        ),
        '=',
        field('value', $._expression),
      ),

    function_declaration: ($) =>
      seq(
        'fn',
        field('name', $.identifier),
        optional(field('type_parameters', $.type_parameters)),
        field('parameters', $.parameters),
        optional(seq('->', field('return_type', $._type))),
        choice(
          field('body', $.block),
          prec.right(seq(repeat1($.contract), optional(field('body', $.block)))),
        ),
      ),

    contract: ($) =>
      choice(
        seq(
          field('keyword', alias(choice('requires', 'ensures', 'costs', 'example'), $.identifier)),
          field('condition', $._expression),
        ),
        seq(
          field('keyword', alias('uses', $.identifier)),
          choice(
            field('effect', $.none),
            prec.right(seq(field('effect', $.identifier), repeat(seq(',', field('effect', $.identifier))))),
          ),
        ),
      ),

    type_parameters: ($) => seq('<', commaSep1($.identifier), '>'),

    parameters: ($) => seq('(', commaSep($.parameter), ')'),

    parameter: ($) =>
      seq(
        field('name', $.identifier),
        optional(seq(':', field('type', $._type))),
        optional(seq('=', field('default', $._expression))),
      ),

    return_statement: ($) => prec.right(seq('return', optional($._expression))),

    if_statement: ($) =>
      seq(
        'if',
        field('condition', choice($._expression, $.let_condition)),
        field('consequence', $.block),
        optional(seq('else', field('alternative', choice($.block, $.if_statement)))),
      ),

    while_statement: ($) =>
      seq(
        'while',
        field('condition', choice($._expression, $.let_condition)),
        field('body', $.block),
      ),

    let_condition: ($) =>
      seq('let', field('pattern', $._pattern), '=', field('value', $._expression)),

    for_statement: ($) =>
      seq(
        'for',
        choice(
          seq(field('name', $.identifier), optional(seq(',', field('name', $.identifier)))),
          field('pattern', $._parts_pattern),
        ),
        'in',
        field('iterable', $._expression),
        field('body', $.block),
      ),

    break_statement: (_) => 'break',

    continue_statement: (_) => 'continue',

    import_statement: ($) =>
      seq(
        'import',
        choice(field('name', $.identifier), seq('{', commaSep1(field('name', $.identifier)), '}')),
        'from',
        field('path', $.string),
      ),

    struct_declaration: ($) =>
      seq(
        'struct',
        field('name', $.identifier),
        optional(field('type_parameters', $.type_parameters)),
        '{',
        repeat(seq(choice($.field_declaration, $.function_declaration), optional(','))),
        '}',
      ),

    field_declaration: ($) =>
      seq(
        field('name', $.identifier),
        ':',
        field('type', $._type),
        optional(seq('=', field('default', $._expression))),
      ),

    type_declaration: ($) =>
      prec.dynamic(
        1,
        prec.right(
          seq(
            field('keyword', alias('type', $.identifier)),
            field('name', $.identifier),
            '=',
            field('type', $._type),
          ),
        ),
      ),

    enum_declaration: ($) =>
      seq(
        'enum',
        field('name', $.identifier),
        optional(field('type_parameters', $.type_parameters)),
        '{',
        repeat(seq($.enum_variant, optional(','))),
        '}',
      ),

    enum_variant: ($) =>
      seq(field('name', $.identifier), optional(seq('(', commaSep1($._type), ')'))),

    test_block: ($) =>
      seq(
        field('keyword', $.identifier),
        field('name', $.string),
        optional(seq(field('keyword', $.identifier), field('error', $.string))),
        field('body', $.block),
      ),

    setup_block: ($) =>
      prec.dynamic(-1, seq(field('keyword', $.identifier), field('body', $.block))),

    select_statement: ($) =>
      prec.dynamic(
        2,
        seq(
          field('keyword', $.identifier),
          '{',
          repeat(seq($.select_arm, optional(','))),
          '}',
        ),
      ),

    select_arm: ($) =>
      seq(
        optional(seq(field('name', $.identifier), '=')),
        field('receive', $.call_expression),
        '=>',
        field('body', choice(prec.dynamic(1, $.block), $._statement)),
      ),

    assignment: ($) =>
      prec.right(
        seq(
          field('left', $._expression),
          field('operator', choice('=', '+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<=', '>>=')),
          field('right', $._expression),
        ),
      ),

    expression_statement: ($) => $._expression,

    block: ($) => seq('{', repeat($._statement), '}'),

    _expression: ($) =>
      choice(
        $.identifier,
        alias('type', $.identifier),
        $.number,
        $.string,
        $.true,
        $.false,
        $.none,
        $.list,
        $.map,
        $.record,
        $.struct_literal,
        $.hole,
        $.function_expression,
        $.match_expression,
        $.parenthesized_expression,
        $.unary_expression,
        $.binary_expression,
        $.range_expression,
        $.pipe_expression,
        $.call_expression,
        $.index_expression,
        $.field_expression,
      ),

    hole: ($) => '?',

    binary_expression: ($) =>
      choice(
        ...[
          ['??', PREC.coalesce],
          ['||', PREC.or],
          ['&&', PREC.and],
          ['==', PREC.equality],
          ['!=', PREC.equality],
          ['<', PREC.comparison],
          ['<=', PREC.comparison],
          ['>', PREC.comparison],
          ['>=', PREC.comparison],
          ['|', PREC.bitor],
          ['^', PREC.bitxor],
          ['&', PREC.bitand],
          ['<<', PREC.shift],
          ['>>', PREC.shift],
          ['+', PREC.term],
          ['-', PREC.term],
          ['*', PREC.factor],
          ['/', PREC.factor],
          ['%', PREC.factor],
        ].map(([operator, precedence]) =>
          prec.left(
            precedence,
            seq(
              field('left', $._expression),
              field('operator', operator),
              field('right', $._expression),
            ),
          ),
        ),
      ),

    pipe_expression: ($) =>
      prec.left(
        PREC.pipe,
        seq(field('value', $._expression), '|>', field('function', $._expression)),
      ),

    range_expression: ($) =>
      prec.right(
        PREC.range,
        seq(
          field('start', $._expression),
          choice('..', '..='),
          field('end', $._expression),
          optional(seq('by', field('step', $._expression))),
        ),
      ),

    slice: ($) =>
      choice(
        seq(optional(field('start', $._expression)), '..'),
        seq(choice('..', '..='), field('end', $._expression)),
      ),

    unary_expression: ($) =>
      prec(PREC.unary, seq(field('operator', choice('-', '!', '~')), field('operand', $._expression))),

    call_expression: ($) =>
      prec(PREC.call, seq(field('function', $._expression), field('arguments', $.arguments))),

    arguments: ($) => seq('(', commaSep(choice($._expression, $.named_argument)), ')'),

    named_argument: ($) =>
      seq(field('name', $.identifier), ':', field('value', $._expression)),

    index_expression: ($) =>
      prec(PREC.call, seq(field('value', $._expression), '[', field('index', choice($._expression, $.slice)), ']')),

    field_expression: ($) =>
      prec(
        PREC.call,
        seq(field('value', $._expression), choice('.', '?.'), field('field', $.identifier)),
      ),

    parenthesized_expression: ($) => seq('(', $._expression, ')'),

    list: ($) => seq('[', commaSep($._expression), ']'),

    map: ($) => seq('[', choice(':', commaSep1($.map_entry)), ']'),

    map_entry: ($) => seq(field('key', $._expression), ':', field('value', $._expression)),

    record: ($) => seq('{', commaSep($.record_field), '}'),

    record_field: ($) =>
      seq(field('name', choice($.identifier, $.string)), ':', field('value', $._expression)),

    struct_literal: ($) =>
      prec.dynamic(1, seq(field('name', $.identifier), '{', commaSep($.record_field), '}')),

    function_expression: ($) =>
      seq(
        'fn',
        optional(field('type_parameters', $.type_parameters)),
        field('parameters', $.parameters),
        optional(seq('->', field('return_type', $._type))),
        repeat($.contract),
        field('body', $.block),
      ),

    match_expression: ($) =>
      seq(
        'match',
        field('value', $._expression),
        '{',
        repeat(seq($.match_arm, optional(','))),
        '}',
      ),

    match_arm: ($) =>
      seq(
        field('pattern', $._pattern),
        optional(seq('if', field('guard', $._expression))),
        '=>',
        field(
          'body',
          choice(
            prec.dynamic(1, $.block),
            $._expression,
            $.return_statement,
            $.break_statement,
            $.continue_statement,
          ),
        ),
      ),

    _pattern: ($) =>
      choice(
        $.identifier,
        $.number,
        $.negative_number,
        $.string,
        $.true,
        $.false,
        $.none,
        $.range_pattern,
        $.variant_pattern,
        $._parts_pattern,
        $.or_pattern,
      ),

    _parts_pattern: ($) => choice($.struct_pattern, $.record_pattern, $.list_pattern),

    negative_number: ($) => seq('-', $.number),

    range_pattern: ($) =>
      seq(
        field('from', choice($.number, $.negative_number)),
        choice('..', '..='),
        field('to', choice($.number, $.negative_number)),
      ),

    variant_pattern: ($) =>
      choice(
        seq(field('enum', $.identifier), '.', field('variant', $.identifier), optional($.bindings)),
        seq(field('variant', $.identifier), $.bindings),
      ),

    bindings: ($) => seq('(', commaSep1($._pattern), ')'),

    struct_pattern: ($) =>
      seq(field('name', $.identifier), '{', commaSep($.field_pattern), '}'),

    record_pattern: ($) => seq('{', commaSep($.field_pattern), '}'),

    field_pattern: ($) =>
      choice(
        field('name', $.identifier),
        seq(
          field('name', choice($.identifier, $.string)),
          ':',
          field('pattern', $._pattern),
        ),
      ),

    list_pattern: ($) => seq('[', commaSep(choice($._pattern, $.rest_pattern)), ']'),

    rest_pattern: ($) => seq('..', optional(field('name', $.identifier))),

    or_pattern: ($) => prec.left(seq($._pattern, '|', $._pattern)),

    _type: ($) =>
      choice(
        alias($.identifier, $.type_identifier),
        $.generic_type,
        $.function_type,
        $.none,
        $.optional_type,
      ),

    generic_type: ($) =>
      seq(
        field('name', alias($.identifier, $.type_identifier)),
        '<',
        commaSep1(field('argument', $._type)),
        '>',
      ),

    function_type: ($) =>
      prec.right(
        seq('fn', '(', commaSep($._type), ')', optional(seq('->', field('return_type', $._type)))),
      ),

    optional_type: ($) => seq($._type, '?'),

    string: ($) =>
      choice(
        seq(
          '"',
          repeat(
            choice($.string_content, $.escape_sequence, $.interpolation, $._inside_text),
          ),
          '"',
        ),
        seq(
          '"""',
          repeat(
            choice(
              alias($._long_content, $.string_content),
              $.escape_sequence,
              $.interpolation,
              $._inside_text,
            ),
          ),
          token.immediate('"""'),
        ),
        token(choice(/r"[^"\n]*"/, /r"""([^"]|"[^"]|""[^"])*"""/)),
      ),

    string_content: (_) =>
      choice(token.immediate(prec(1, /[^"\\$\n]+/)), token.immediate('$')),

    _long_content: (_) =>
      choice(token.immediate(prec(1, /[^"\\$]+/)), token.immediate(/\$|"/)),

    escape_sequence: (_) => token.immediate(/\\([nrt0"\\$]|u\{[0-9a-fA-F]+\})/),

    interpolation: ($) => seq(token.immediate('${'), $._expression, '}'),

    number: (_) =>
      choice(
        /0x[0-9a-fA-F]+(_[0-9a-fA-F]+)*/,
        /0o[0-7]+(_[0-7]+)*/,
        /0b[01]+(_[01]+)*/,
        /\d+(_\d+)*(\.\d+(_\d+)*([eE][+-]?\d+(_\d+)*)?|[eE][+-]?\d+(_\d+)*)/,
        seq(/\d+(_\d+)*/, optional(token.immediate('.'))),
      ),

    true: (_) => 'true',

    false: (_) => 'false',

    none: (_) => 'none',

    identifier: (_) => /[A-Za-z_][A-Za-z0-9_]*/,

    comment: (_) => token(seq('//', /.*/)),
  },
});
