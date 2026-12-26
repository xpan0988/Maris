from tide import tide


def test_all_hours():
    for hour in range(24):
        expected = "HIGH" if hour in (7, 19) else "LOW"
        actual = tide(hour)
        assert actual == expected, f"hour {hour}: expected {expected}, got {actual}"
    print("All 24 hours passed: HIGH at 7 and 19, LOW otherwise.")


if __name__ == "__main__":
    test_all_hours()
