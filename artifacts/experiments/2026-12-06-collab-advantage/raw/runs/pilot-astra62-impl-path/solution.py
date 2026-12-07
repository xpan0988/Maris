def normalize_path(path):
    """Normalize a POSIX path using only its lexical components."""
    if path.startswith("//") and not path.startswith("///"):
        prefix = "//"
    elif path.startswith("/"):
        prefix = "/"
    else:
        prefix = ""

    components = []
    for part in path.split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            if components and components[-1] != "..":
                components.pop()
            elif not prefix:
                components.append(part)
        else:
            components.append(part)

    return (prefix + "/".join(components)) or "."
