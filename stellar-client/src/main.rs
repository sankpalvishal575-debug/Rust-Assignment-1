use std::time::Duration;

use soroban_client::{
    Options, Server,
    account::{Account, AccountBehavior},
    contract::ContractBehavior,
    keypair::{Keypair, KeypairBehavior},
    network::{NetworkPassphrase, Networks},
    soroban_rpc::TransactionStatus,
    transaction::{TransactionBehavior, TransactionBuilder, TransactionBuilderBehavior},
    xdr::{LedgerEntryData, ScSymbol, ScVal},
};

const CONTRACT_ID: &str = "CCSBCZOTTODN7P2IUKQKYBUWKIYLSR5VYZ7BYV5QA2BGB7VEYBD74SQ6";

const PUBLIC_KEY: &str = "GAD6KEQ4AWZODSRV25WKS6ZQN5DH5LAN6BPXVPQAXMBYWYOM777H7OEM";

fn read_counter(
    entry: &soroban_client::soroban_rpc::LedgerEntryResult,
) -> Result<u32, Box<dyn std::error::Error>> {
    match entry.to_data() {
        LedgerEntryData::ContractData(data) => match data.val {
            ScVal::ContractInstance(instance) => {
                if let Some(storage) = instance.storage {
                    let counter_key = ScVal::Symbol(ScSymbol::try_from("COUNTER").unwrap());

                    for item in storage.iter() {
                        if item.key == counter_key {
                            if let ScVal::U32(value) = item.val {
                                return Ok(value);
                            }
                        }
                    }
                }

                Ok(0)
            }

            _ => Err("Contract data is not a ContractInstance".into()),
        },

        _ => Err("Ledger entry is not ContractData".into()),
    }
}

async fn get_counter(server: &Server) -> Result<u32, Box<dyn std::error::Error>> {
    // Special key used to retrieve the contract instance itself.
    let instance_key = ScVal::LedgerKeyContractInstance;

    let entry = server
        .get_contract_data(
            CONTRACT_ID,
            instance_key,
            soroban_client::Durability::Persistent,
        )
        .await?;

    read_counter(&entry)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = Server::new("https://soroban-testnet.stellar.org", Options::default())?;

    println!("Connected to Stellar Testnet!");

    let before = get_counter(&server).await?;
    println!("Value before increment: {}", before);

    let secret_key = std::env::var("STELLAR_SECRET_KEY")
        .map_err(|_| "STELLAR_SECRET_KEY environment variable not set")?;

    let keypair = Keypair::from_secret(&secret_key)?;
    let public_key = keypair.public_key();
    if public_key != PUBLIC_KEY {
        return Err("Secret key does not belong to the Vishal account".into());
    }
    let account_data = server.get_account(&public_key).await?;
    let mut source_account = Account::new(&public_key, &account_data.sequence_number())?;

    let contract = soroban_client::contract::Contracts::new(CONTRACT_ID)?;
    let operation = contract.call("increment", None);
    let transaction = TransactionBuilder::new(&mut source_account, Networks::testnet(), None)
        .fee(1000u32)
        .add_operation(operation)
        .build();

    println!("Calling increment()...");

    let mut prepared = server.prepare_transaction(&transaction).await?;
    prepared.sign(&[keypair]);

    let response = server.send_transaction(prepared).await?;
    println!("Transaction submitted!");
    println!("Transaction hash: {}", response.hash);

    let result = server
        .wait_transaction(&response.hash, Duration::from_secs(30))
        .await
        .map_err(|(err, _)| format!("Transaction polling failed: {:?}", err))?;

    if result.status != TransactionStatus::Success {
        return Err(format!("Transaction failed: {:?}", result.status).into());
    }

    println!("Transaction successful!");

    let after = get_counter(&server).await?;
    println!("Value after increment: {}", after);

    if after == before + 1 {
        println!();
        println!("SUCCESS: {} -> {}", before, after);
    } else {
        println!();
        println!("Unexpected result: {} -> {}", before, after);
    }
    Ok(())
}
