def normalize_path(path):
    """Return the lexical POSIX normalization of *path*."""
    if path == "":
        return "."

    if path.startswith("/"):
        if path.startswith("//") and not path.startswith("///"):
            prefix = "//"
        else:
            prefix = "/"
        absolute = True
        rest = path[len(prefix):]
    else:
        prefix = ""
        absolute = False
        rest = path

    components = []
    for component in rest.split("/"):
        if component == "" or component == ".":
            continue
        if component == "..":
            if components and components[-1] != "..":
                components.pop()
            elif not absolute:
                components.append(component)
        else:
            components.append(component)

    if components:
        return prefix + "/".join(components)
    return prefix if absolute else "."
