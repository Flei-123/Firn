# oracle_java <java args>...: runs a vanilla oracle without leaving log files behind (source it; needs JDK25).
ORACLE_LOG_CONFIG=$(cd "$(dirname "${BASH_SOURCE[0]}")/oracle" && pwd)/log4j2.xml

oracle_java() {
    "$JDK25/bin/java" "-Dlog4j2.configurationFile=$ORACLE_LOG_CONFIG" "$@"
}
