use std::ptr::null_mut;

use duckdb_odbc_tests::*;

// SQL_DBMS_VER has to be the version the engine itself reports
fn connect_and_get_library_version() -> (SQLHANDLE, SQLHANDLE, String) {
    let (env, dbc) = connect_to_database();

    // The version according to the engine
    let mut expected_buf = vec![0u8; 64];
    let mut expected_len: SQLLEN = 0;
    let hstmt = alloc_statement(dbc);
    unsafe {
        exec_sql(hstmt, "SELECT library_version FROM pragma_version()");
        execute_and_check!("SQLFetch", hstmt, SQLFetch, hstmt);
        execute_and_check!(
            "SQLGetData",
            hstmt,
            SQLGetData,
            hstmt,
            1,
            SQL_C_CHAR,
            expected_buf.as_mut_ptr().cast(),
            expected_buf.len() as SQLLEN,
            &mut expected_len
        );
    }

    let expected = String::from_utf8_lossy(&expected_buf[..expected_len as usize]).into_owned();
    assert!(!expected.is_empty());
    close_and_free_statement(hstmt);
    (env, dbc, expected)
}

#[test]
fn test_sqlgetinfo_sql_dbms_ver_sqlgetinfo() {
    let (env, dbc, expected) = connect_and_get_library_version();

    let mut buf = vec![b'x'; 64];
    let mut len: SQLSMALLINT = -1;
    let ret = unsafe {
        SQLGetInfo(
            dbc,
            SQL_DBMS_VER,
            buf.as_mut_ptr().cast(),
            buf.len() as SQLSMALLINT,
            &mut len,
        )
    };
    assert_eq!(ret, SQL_SUCCESS);
    assert_eq!(len, expected.len() as SQLSMALLINT);
    assert_eq!(convert_to_string(&buf), expected);

    disconnect_from_database(env, dbc);
}

#[test]
fn test_sqlgetinfo_sql_dbms_ver_sqlgetinfo_length_only() {
    let (env, dbc, expected) = connect_and_get_library_version();

    let mut len: SQLSMALLINT = -1;
    let ret = unsafe { SQLGetInfo(dbc, SQL_DBMS_VER, null_mut(), 0, &mut len) };
    assert_eq!(ret, SQL_SUCCESS);
    assert_eq!(len, expected.len() as SQLSMALLINT);

    disconnect_from_database(env, dbc);
}

#[test]
fn test_sqlgetinfo_sql_dbms_ver_sqlgetinfow() {
    let (env, dbc, expected) = connect_and_get_library_version();

    let mut len: SQLSMALLINT = -1;
    let ret = unsafe { SQLGetInfoW(dbc, SQL_DBMS_VER, null_mut(), 0, &mut len) };
    assert_eq!(ret, SQL_SUCCESS);
    assert_eq!(len, (expected.len() * size_of::<SQLWCHAR>()) as SQLSMALLINT);

    disconnect_from_database(env, dbc);
}

// "##.##.####" and the version of the driver, whose first three numbers are the version of DuckDB
#[test]
fn test_sql_get_info_sql_driver_ver() {
    let (env, dbc, library_version) = connect_and_get_library_version();
    let mut buf = [0u8; 64];
    let mut len: SQLSMALLINT = 0;
    let ret = unsafe {
        SQLGetInfo(
            dbc,
            SQL_DRIVER_VER,
            buf.as_mut_ptr().cast(),
            buf.len() as SQLSMALLINT,
            &mut len,
        )
    };
    assert_eq!(ret, SQL_SUCCESS);
    let version = std::str::from_utf8(&buf[..len as usize]).unwrap();

    let (odbc_form, driver_version) = version.split_once(' ').unwrap();
    let numbers: Vec<u32> = driver_version
        .split('.')
        .map(|n| n.parse().unwrap())
        .collect();
    let [major, minor, patch, revision] = numbers[..] else {
        panic!("{version}")
    };
    assert_eq!(
        odbc_form,
        format!("{major:02}.{minor:02}.{:04}", patch * 100 + revision)
    );
    let duckdb_version = library_version.trim_start_matches('v').split('-').next();
    assert_eq!(
        duckdb_version,
        Some(format!("{major}.{minor}.{patch}").as_str())
    );

    disconnect_from_database(env, dbc);
}
