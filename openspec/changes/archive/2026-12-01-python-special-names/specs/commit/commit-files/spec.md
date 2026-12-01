## MODIFIED Requirements

### Requirement: Files section: Python is coloured as PyCharm colours it, from ruff's tree

Python (`.py`) and its stubs (`.pyi`) MUST be coloured as PyCharm colours them without resolving a name, from ruff's
tree and tokens: in the roles of its scenarios, a built-in as a predefined symbol until the file binds it, and a name of
the data model as a special name, in another colour.

#### Scenario: The grammars of Python
- **WHEN** a diff shows a `.py` or a `.pyi` file
- **THEN** it is read as Python, a stub by the rules of a stub
  [@test] psi-syntax:crates/code-symbols/src/python/highlight_test.rs (`a_python_file_and_a_stub_have_their_grammars`)

#### Scenario: The roles of Python
- **WHEN** a Python file has a class with a method, a decorator, a keyword argument and a call of a built-in
- **THEN** the names of the class and the method are declarations, the decorator is its `@` and its dotted name, the first parameter is `self`, the keyword argument is a named argument
- **AND** the built-in is a predefined symbol until the file rebinds its name, and a method or an attribute of the data model (`__init__`, `__slots__`, `x.__class__`) a special name
  [@test] psi-syntax:crates/code-symbols/src/python/highlight_test.rs (`a_def_and_a_class_are_declarations`, `a_decorator_is_its_at_and_its_dotted_name`, `the_first_parameter_of_a_method_is_self`, `a_keyword_argument_is_a_named_argument`, `a_builtin_is_predefined_until_the_file_rebinds_it`)

#### Scenario: The strings and comments of Python
- **WHEN** a Python file has an f-string, strings of each prefix, a docstring and comments
- **THEN** the fields of the f-string are coloured apart from its text, the escapes follow the prefix of the string, and the docstring is a doc comment
  [@test] psi-syntax:crates/code-symbols/src/python/highlight_test.rs (`the_fields_of_an_f_string_are_coloured_apart_from_its_text`, `escapes_follow_the_prefix_of_the_string`, `a_docstring_is_a_doc_comment`, `comments_numbers_and_strings_are_the_lexer_s`)

#### Scenario: A change of a Python file proves nothing
- **WHEN** a review changes a Python file
- **THEN** its change is counted to read and cannot be proven, as a file of no grammar: the highlighting of Python has no tokens to prove a run by
  [@test] crates/review-plan/src/reading_test.rs (`a_change_of_a_python_file_cannot_be_proven_by_its_highlighting`)
