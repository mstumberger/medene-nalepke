//! Podatki zaslonov brez okna: uvoz CSV, serije, dnevnik tiska in datoteke z dizajni.
//! Vse, kar pride iz datotek, je nezaupljivo: omejena velikost, nič se ne izvede.
pub mod csv;
pub mod log;
pub mod package;
pub mod safety;
pub mod series;
