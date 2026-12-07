def normalize_path(path):
    prefix = ""
    if path.startswith("/"):
        prefix = "//" if path.startswith("//") and not path.startswith("///") else "/"

    components = []
    for component in path.split("/"):
        if component in ("", "."):
            continue
        if component == "..":
            if components and components[-1] != "..":
                components.pop()
            elif not prefix:
                components.append(component)
        else:
            components.append(component)

    return prefix + "/".join(components) or "."
